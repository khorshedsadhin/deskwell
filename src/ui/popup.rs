//! The reminder popup: a small card in the bottom right corner.
//!
//! It never takes the keyboard focus, and it is hidden from screen sharing.
//! Sizes are in units of 1/96 inch, which Direct2D scales to the screen.

use std::cell::{Cell, RefCell};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Direct2D::{
                Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_COLOR_F},
                D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
                D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
                D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT, D2D1CreateFactory,
                ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
            },
            DirectWrite::{
                DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_TEXT_ALIGNMENT_CENTER, DWriteCreateFactory, IDWriteFactory,
                IDWriteTextFormat,
            },
            Dwm::{
                DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
                DwmSetWindowAttribute,
            },
            Gdi::{
                GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
                MonitorFromPoint, ValidateRect,
            },
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, GWLP_USERDATA, GetWindowLongPtrW, GetWindowRect,
                HWND_TOPMOST, IDC_ARROW, IsWindowVisible, LoadCursorW, MA_NOACTIVATE,
                RegisterClassW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowDisplayAffinity,
                SetWindowLongPtrW, SetWindowPos, ShowWindow, WDA_EXCLUDEFROMCAPTURE,
                WM_DISPLAYCHANGE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
                WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
                WindowFromPoint,
            },
        },
    },
    core::{HSTRING, PCWSTR, Result, w},
};

const WIDTH: f32 = 364.0;
const HEIGHT: f32 = 152.0;
/// Space between the popup and the edges of the screen.
const SCREEN_MARGIN: f32 = 12.0;

const ICON: D2D_RECT_F = rect(20.0, 20.0, 40.0, 40.0);
const TITLE: D2D_RECT_F = rect(76.0, 17.0, 268.0, 24.0);
const TEXT: D2D_RECT_F = rect(76.0, 43.0, 268.0, 42.0);
const SNOOZE: D2D_RECT_F = rect(76.0, 100.0, 130.0, 32.0);
const GOT_UP: D2D_RECT_F = rect(214.0, 100.0, 130.0, 32.0);
const BUTTON_RADIUS: f32 = 5.0;

/// A walking person in the icon font of Windows.
const WALK_ICON: &str = "\u{E805}";

#[derive(Clone, Copy, PartialEq)]
pub enum Button {
    /// "In 10 minutes"
    Snooze,
    /// "I got up"
    GotUp,
}

pub struct Popup {
    window: HWND,
    /// The window keeps a pointer to this, so it must not move.
    state: Box<State>,
}

struct State {
    /// How long the user has been sitting.
    minutes: Cell<u64>,
    hovered: Cell<Option<Button>>,
    pressed: Cell<Option<Button>>,
    clicked: Cell<Option<Button>>,
    dpi: Cell<f32>,
    factory: ID2D1Factory,
    fonts: Fonts,
    /// Exists only while the popup is visible, to save memory.
    canvas: RefCell<Option<ID2D1HwndRenderTarget>>,
}

struct Fonts {
    icon: IDWriteTextFormat,
    title: IDWriteTextFormat,
    text: IDWriteTextFormat,
    button: IDWriteTextFormat,
}

struct Colors {
    background: u32,
    border: u32,
    title: u32,
    text: u32,
    button: u32,
    button_hovered: u32,
    button_border: u32,
    icon: u32,
    icon_background: u32,
}

const LIGHT: Colors = Colors {
    background: 0xF9F9F9,
    border: 0xD0D0D0,
    title: 0x1A1A1A,
    text: 0x5A5A5A,
    button: 0xFFFFFF,
    button_hovered: 0xF0F0F0,
    button_border: 0xD0D0D0,
    icon: 0x1B7A50,
    icon_background: 0xD9F0E4,
};

const DARK: Colors = Colors {
    background: 0x2B2B2B,
    border: 0x454545,
    title: 0xFFFFFF,
    text: 0xC8C8C8,
    button: 0x3A3A3A,
    button_hovered: 0x464646,
    button_border: 0x4F4F4F,
    icon: 0x7FD6A8,
    icon_background: 0x24473A,
};

impl Popup {
    /// Creates the popup without showing it.
    pub fn new() -> Result<Self> {
        let state = Box::new(State {
            minutes: Cell::default(),
            hovered: Cell::default(),
            pressed: Cell::default(),
            clicked: Cell::default(),
            dpi: Cell::new(96.0),
            // SAFETY: no preconditions.
            factory: unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? },
            fonts: Fonts::load()?,
            canvas: RefCell::default(),
        });
        // SAFETY: the window gets a pointer to `state`, which lives in a box
        // for as long as the app runs.
        let window = unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: w!("DeskWellPopup"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class.lpszClassName,
                w!("DeskWell: time to get up"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )?;
            SetWindowLongPtrW(window, GWLP_USERDATA, &raw const *state as isize);
            let corners = DWMWCP_ROUND;
            // Old versions of Windows do not support these two. The popup
            // still works there, but is visible in screen sharing.
            let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
            let _ = DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corners).cast(),
                size_of_val(&corners) as u32,
            );
            window
        };
        Ok(Self { window, state })
    }

    /// Shows the popup, or updates it if it is already visible. Returns
    /// whether it was hidden before.
    pub fn show(&self, minutes: u64) -> bool {
        let changed = self.state.minutes.replace(minutes) != minutes;
        // SAFETY: `window` is valid for as long as the app runs.
        unsafe {
            let was_hidden = !IsWindowVisible(self.window).as_bool();
            if was_hidden {
                self.state.clicked.set(None);
                self.state.pressed.set(None);
                self.state.hovered.set(None);
                self.state.place(self.window);
            } else if changed {
                let _ = InvalidateRect(Some(self.window), None, false);
            }
            was_hidden
        }
    }

    /// Whether another window is on top of the middle of the popup.
    pub fn is_covered(&self) -> bool {
        let mut area = RECT::default();
        // SAFETY: `window` is valid for as long as the app runs.
        unsafe {
            let _ = GetWindowRect(self.window, &mut area);
            let middle = POINT {
                x: (area.left + area.right) / 2,
                y: (area.top + area.bottom) / 2,
            };
            WindowFromPoint(middle) != self.window
        }
    }

    pub fn hide(&self) {
        // SAFETY: `window` is valid for as long as the app runs.
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
        }
        self.state.canvas.replace(None);
    }

    /// The button clicked since the last call.
    pub fn take_click(&self) -> Option<Button> {
        self.state.clicked.take()
    }
}

/// Handles the messages Windows sends to the popup.
extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the pointer is either null or the `State` set in `Popup::new`,
    // which is only used through shared references.
    let state = unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const State).as_ref() };
    if let Some(state) = state {
        match message {
            WM_PAINT => {
                state.paint(window);
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                state.hover(window, state.button_at(lparam));
                return LRESULT(0);
            }
            WM_MOUSELEAVE => {
                state.hover(window, None);
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                state.pressed.set(state.button_at(lparam));
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                let pressed = state.pressed.take();
                if pressed.is_some() && pressed == state.button_at(lparam) {
                    state.clicked.set(pressed);
                }
                return LRESULT(0);
            }
            // A click must not take the focus from the app in use.
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            // SAFETY: `window` is valid while it receives messages.
            WM_DISPLAYCHANGE if unsafe { IsWindowVisible(window).as_bool() } => {
                state.place(window);
            }
            _ => {}
        }
    }
    // SAFETY: passes on exactly what Windows sent.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

impl State {
    /// Shows the popup in the bottom right corner of the main screen.
    fn place(&self, window: HWND) {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut dpi, mut dpi_y) = (96, 96);
        // SAFETY: `info` has its size set, and `window` is valid.
        unsafe {
            let monitor = MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY);
            let _ = GetMonitorInfoW(monitor, &mut info);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        }
        self.dpi.set(dpi as f32);
        // The old canvas has the old size.
        self.canvas.replace(None);

        let work_area: RECT = info.rcWork;
        let (width, height) = (self.pixels(WIDTH), self.pixels(HEIGHT));
        let margin = self.pixels(SCREEN_MARGIN);
        // SAFETY: `window` is valid.
        unsafe {
            let _ = SetWindowPos(
                window,
                Some(HWND_TOPMOST),
                work_area.right - width - margin,
                work_area.bottom - height - margin,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = InvalidateRect(Some(window), None, false);
        }
    }

    fn pixels(&self, size: f32) -> i32 {
        (size * self.dpi.get() / 96.0).round() as i32
    }

    /// The button under the mouse. `lparam` holds its position in pixels.
    fn button_at(&self, lparam: LPARAM) -> Option<Button> {
        let scale = 96.0 / self.dpi.get();
        let x = f32::from(lparam.0 as i16) * scale;
        let y = f32::from((lparam.0 >> 16) as i16) * scale;
        button_at(x, y)
    }

    fn hover(&self, window: HWND, button: Option<Button>) {
        if self.hovered.replace(button) == button {
            return;
        }
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: window,
            dwHoverTime: 0,
        };
        // SAFETY: `track` has its size set, and `window` is valid.
        unsafe {
            if button.is_some() {
                let _ = TrackMouseEvent(&mut track);
            }
            let _ = InvalidateRect(Some(window), None, false);
        }
    }

    fn paint(&self, window: HWND) {
        // SAFETY: `window` is valid. This tells Windows that it is painted.
        unsafe {
            let _ = ValidateRect(Some(window), None);
        }
        // Drawing can fail when the graphics driver restarts. A new canvas is
        // then made for the next paint.
        if self.draw(window).is_err() {
            self.canvas.replace(None);
        }
    }

    fn draw(&self, window: HWND) -> Result<()> {
        let colors = if uses_light_theme() { &LIGHT } else { &DARK };
        let mut canvas = self.canvas.borrow_mut();
        let canvas = match &mut *canvas {
            Some(canvas) => canvas,
            empty => empty.insert(self.new_canvas(window)?),
        };
        let border = to_colorref(colors.border);
        // SAFETY: plain Direct2D calls between BeginDraw and EndDraw.
        unsafe {
            let _ = DwmSetWindowAttribute(
                window,
                DWMWA_BORDER_COLOR,
                (&raw const border).cast(),
                size_of_val(&border) as u32,
            );
            canvas.BeginDraw();
            canvas.Clear(Some(&to_color(colors.background)));

            let circle = rounded(ICON, (ICON.right - ICON.left) / 2.0);
            canvas.FillRoundedRectangle(&circle, &brush(canvas, colors.icon_background)?);
            draw_text(canvas, WALK_ICON, &self.fonts.icon, ICON, colors.icon)?;

            draw_text(
                canvas,
                "Time to get up",
                &self.fonts.title,
                TITLE,
                colors.title,
            )?;
            let text = format!(
                "You have been sitting for {} min.\nTake a 5 minute walk.",
                self.minutes.get()
            );
            draw_text(canvas, &text, &self.fonts.text, TEXT, colors.text)?;

            self.draw_button(canvas, Button::Snooze, colors)?;
            self.draw_button(canvas, Button::GotUp, colors)?;
            canvas.EndDraw(None, None)
        }
    }

    fn draw_button(
        &self,
        canvas: &ID2D1HwndRenderTarget,
        button: Button,
        colors: &Colors,
    ) -> Result<()> {
        let (label, area) = match button {
            Button::Snooze => ("In 10 minutes", SNOOZE),
            Button::GotUp => ("I got up", GOT_UP),
        };
        let fill = if self.hovered.get() == Some(button) {
            colors.button_hovered
        } else {
            colors.button
        };
        // Half a unit inside, so the 1 unit wide border stays sharp.
        let outline = D2D_RECT_F {
            left: area.left + 0.5,
            top: area.top + 0.5,
            right: area.right - 0.5,
            bottom: area.bottom - 0.5,
        };
        let shape = rounded(outline, BUTTON_RADIUS);
        // SAFETY: called between BeginDraw and EndDraw.
        unsafe {
            canvas.FillRoundedRectangle(&shape, &brush(canvas, fill)?);
            canvas.DrawRoundedRectangle(&shape, &brush(canvas, colors.button_border)?, 1.0, None);
        }
        draw_text(canvas, label, &self.fonts.button, area, colors.title)
    }

    fn new_canvas(&self, window: HWND) -> Result<ID2D1HwndRenderTarget> {
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            // Drawing without the graphics card uses much less memory.
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            dpiX: self.dpi.get(),
            dpiY: self.dpi.get(),
            ..Default::default()
        };
        let window_properties = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: window,
            pixelSize: D2D_SIZE_U {
                width: self.pixels(WIDTH) as u32,
                height: self.pixels(HEIGHT) as u32,
            },
            ..Default::default()
        };
        // SAFETY: both structs are valid, and so is the window.
        unsafe {
            self.factory
                .CreateHwndRenderTarget(&properties, &window_properties)
        }
    }
}

impl Fonts {
    fn load() -> Result<Self> {
        // SAFETY: no preconditions.
        let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let font = |name: PCWSTR, size: f32, weight: DWRITE_FONT_WEIGHT| unsafe {
            // SAFETY: the names are fixed strings that end in a zero.
            factory.CreateTextFormat(
                name,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-us"),
            )
        };
        let fonts = Self {
            icon: font(w!("Segoe MDL2 Assets"), 22.0, DWRITE_FONT_WEIGHT_NORMAL)?,
            title: font(w!("Segoe UI"), 16.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
            text: font(w!("Segoe UI"), 14.0, DWRITE_FONT_WEIGHT_NORMAL)?,
            button: font(w!("Segoe UI"), 14.0, DWRITE_FONT_WEIGHT_NORMAL)?,
        };
        for centered in [&fonts.icon, &fonts.button] {
            // SAFETY: plain setters on valid objects.
            unsafe {
                centered.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                centered.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            }
        }
        Ok(fonts)
    }
}

fn draw_text(
    canvas: &ID2D1HwndRenderTarget,
    text: &str,
    font: &IDWriteTextFormat,
    area: D2D_RECT_F,
    color: u32,
) -> Result<()> {
    // SAFETY: called between BeginDraw and EndDraw.
    unsafe {
        canvas.DrawText(
            &HSTRING::from(text),
            font,
            &area,
            &brush(canvas, color)?,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
    Ok(())
}

fn brush(canvas: &ID2D1HwndRenderTarget, color: u32) -> Result<ID2D1SolidColorBrush> {
    // SAFETY: the canvas is valid.
    unsafe { canvas.CreateSolidColorBrush(&to_color(color), None) }
}

fn button_at(x: f32, y: f32) -> Option<Button> {
    let is_in = |area: D2D_RECT_F| {
        (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
    };
    if is_in(SNOOZE) {
        Some(Button::Snooze)
    } else if is_in(GOT_UP) {
        Some(Button::GotUp)
    } else {
        None
    }
}

/// Whether Windows is set to light mode for apps.
fn uses_light_theme() -> bool {
    let mut value = 1u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the value is a DWORD, and `size` is the size of `value`.
    // If reading fails, `value` stays 1, which is the Windows default.
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        );
    }
    value != 0
}

const fn rect(x: f32, y: f32, width: f32, height: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

fn rounded(rect: D2D_RECT_F, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    }
}

/// Turns 0xRRGGBB into a Direct2D color.
fn to_color(rgb: u32) -> D2D1_COLOR_F {
    let part = |shift: u32| (rgb >> shift & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: part(16),
        g: part(8),
        b: part(0),
        a: 1.0,
    }
}

/// Turns 0xRRGGBB into the 0xBBGGRR that older Windows functions use.
fn to_colorref(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_button_under_the_mouse() {
        assert!(button_at(SNOOZE.left + 5.0, SNOOZE.top + 5.0) == Some(Button::Snooze));
        assert!(button_at(GOT_UP.left + 5.0, GOT_UP.top + 5.0) == Some(Button::GotUp));
        assert!(button_at(SNOOZE.right + 2.0, SNOOZE.top + 5.0).is_none());
    }

    #[test]
    fn colorref_swaps_red_and_blue() {
        assert_eq!(to_colorref(0x112233), 0x332211);
    }
}

//! The icon next to the clock, and its menu.

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NIM_SETVERSION, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                GWLP_USERDATA, GetSystemMetrics, GetWindowLongPtrW, HICON, HMENU, IMAGE_ICON,
                LR_DEFAULTCOLOR, LoadImageW, MENU_ITEM_FLAGS, MF_CHECKED, MF_POPUP, MF_SEPARATOR,
                MF_STRING, PostMessageW, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON,
                SM_CYSMICON, SetForegroundWindow, SetWindowLongPtrW, TPM_NONOTIFY, TPM_RETURNCMD,
                TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU, WM_NULL,
                WNDCLASSW, WS_POPUP,
            },
        },
    },
    core::{HSTRING, PCWSTR, Result, w},
};

/// The message the icon sends when it is clicked.
const WM_TRAY: u32 = WM_APP + 1;
/// `build.rs` gives the icon this number inside the exe.
const ICON_ID: usize = 1;
const REMIND_CHOICES: [u64; 4] = [30, 35, 45, 60];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    RemindEvery(u64),
    PauseOneHour,
    PauseToday,
    Resume,
    StartWithWindows(bool),
    Quit,
}

pub struct MenuContent {
    /// Such as "Sitting for 22 min".
    pub status: String,
    /// The name of each day and its sitting time.
    pub days: Vec<(String, String)>,
    pub remind_minutes: u64,
    pub is_paused: bool,
    pub starts_with_windows: bool,
}

pub struct Tray {
    window: HWND,
    /// The window keeps a pointer to this, so it must not move.
    state: Box<State>,
}

struct State {
    icon: HICON,
    tooltip: Cell<[u16; 128]>,
    /// Where on the screen the icon was clicked.
    clicked: Cell<Option<(i32, i32)>>,
    /// Windows sends this message when the taskbar was restarted.
    taskbar_created: u32,
}

impl Tray {
    /// Adds the icon to the taskbar.
    pub fn new(tooltip: &str) -> Result<Self> {
        // SAFETY: the window gets a pointer to `state`, which lives in a box
        // for as long as the window is used.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let icon = LoadImageW(
                Some(instance.into()),
                PCWSTR(ICON_ID as *const u16),
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_DEFAULTCOLOR,
            )?;
            let state = Box::new(State {
                icon: HICON(icon.0),
                tooltip: Cell::new(to_tooltip(tooltip)),
                clicked: Cell::default(),
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            });
            let class = WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance.into(),
                lpszClassName: w!("DeskWellTray"),
                ..Default::default()
            };
            RegisterClassW(&class);
            // This window is never shown. It only receives messages.
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class.lpszClassName,
                w!("DeskWell"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            SetWindowLongPtrW(window, GWLP_USERDATA, &raw const *state as isize);
            // At sign-in the taskbar may not be ready yet. Windows then sends
            // `taskbar_created` later, which adds the icon.
            state.add_icon(window);
            Ok(Self { window, state })
        }
    }

    /// Sets the text shown when the mouse is over the icon.
    pub fn set_tooltip(&self, text: &str) {
        let tooltip = to_tooltip(text);
        if self.state.tooltip.replace(tooltip) != tooltip {
            // SAFETY: the data is complete and the window is valid.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &self.state.icon_data(self.window));
            }
        }
    }

    /// Where the icon was clicked since the last call.
    pub fn take_click(&self) -> Option<(i32, i32)> {
        self.state.clicked.take()
    }

    /// Shows the menu and waits until the user picks something or closes it.
    pub fn show_menu(&self, (x, y): (i32, i32), content: &MenuContent) -> Result<Option<Command>> {
        let mut menu = Menu::new()?;
        menu.fill(content)?;
        // SAFETY: the menu and the window are valid. A tray menu only closes
        // on an outside click if its window is in the foreground, and it needs
        // an extra message afterwards. Both are documented by Microsoft.
        let picked = unsafe {
            let _ = SetForegroundWindow(self.window);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
            let picked = TrackPopupMenu(menu.handle, flags, x, y, None, self.window, None);
            let _ = PostMessageW(Some(self.window), WM_NULL, WPARAM(0), LPARAM(0));
            picked.0 as usize
        };
        Ok(menu.command(picked))
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: the data is complete and the window is valid.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.state.icon_data(self.window));
        }
    }
}

impl State {
    fn add_icon(&self, window: HWND) {
        let data = self.icon_data(window);
        // SAFETY: the data is complete and the window is valid.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &data);
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }

    fn icon_data(&self, window: HWND) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_TRAY,
            hIcon: self.icon,
            szTip: self.tooltip.get(),
            ..Default::default()
        };
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        data
    }
}

/// Handles the messages Windows sends to the hidden window.
extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the pointer is either null or the `State` set in `Tray::new`,
    // which is only used through shared references.
    let state = unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const State).as_ref() };
    if let Some(state) = state {
        if message == WM_TRAY {
            let event = lparam.0 as u32 & 0xFFFF;
            if event == NIN_SELECT || event == WM_CONTEXTMENU {
                let x = i32::from(wparam.0 as i16);
                let y = i32::from((wparam.0 >> 16) as i16);
                state.clicked.set(Some((x, y)));
                // Wakes up the message loop, which then shows the menu.
                // SAFETY: `window` is valid while it receives messages.
                unsafe {
                    let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
                }
            }
            return LRESULT(0);
        }
        if message == state.taskbar_created {
            state.add_icon(window);
        }
    }
    // SAFETY: passes on exactly what Windows sent.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// A menu that remembers which command belongs to which item.
struct Menu {
    handle: HMENU,
    commands: Vec<Command>,
}

impl Menu {
    fn new() -> Result<Self> {
        Ok(Self {
            // SAFETY: no preconditions.
            handle: unsafe { CreatePopupMenu()? },
            commands: Vec::new(),
        })
    }

    fn fill(&mut self, content: &MenuContent) -> Result<()> {
        let menu = self.handle;
        add_text(menu, &content.status)?;

        let days = self.add_submenu("Last 7 days")?;
        for (day, time) in &content.days {
            // A tab lines up the times on the right.
            add_text(days, &format!("{day}\t{time}"))?;
        }
        add_separator(menu)?;

        let remind = self.add_submenu("Remind me every")?;
        for minutes in REMIND_CHOICES {
            let is_current = minutes == content.remind_minutes;
            self.add_command(
                remind,
                &format!("{minutes} min"),
                is_current,
                Command::RemindEvery(minutes),
            )?;
        }
        if content.is_paused {
            self.add_command(menu, "Resume reminders", false, Command::Resume)?;
        } else {
            let pause = self.add_submenu("Pause")?;
            self.add_command(pause, "1 hour", false, Command::PauseOneHour)?;
            self.add_command(pause, "Rest of today", false, Command::PauseToday)?;
        }
        self.add_command(
            menu,
            "Start with Windows",
            content.starts_with_windows,
            Command::StartWithWindows(!content.starts_with_windows),
        )?;
        add_separator(menu)?;

        self.add_command(menu, "Quit", false, Command::Quit)
    }

    fn add_command(
        &mut self,
        menu: HMENU,
        label: &str,
        is_checked: bool,
        command: Command,
    ) -> Result<()> {
        self.commands.push(command);
        let check = if is_checked {
            MF_CHECKED
        } else {
            MENU_ITEM_FLAGS(0)
        };
        // Numbers start at 1, because 0 means that nothing was picked.
        append(menu, MF_STRING | check, self.commands.len(), label)
    }

    /// Windows also deletes a submenu when its parent is deleted.
    fn add_submenu(&self, label: &str) -> Result<HMENU> {
        // SAFETY: no preconditions.
        let submenu = unsafe { CreatePopupMenu()? };
        append(self.handle, MF_POPUP, submenu.0 as usize, label)?;
        Ok(submenu)
    }

    fn command(&self, number: usize) -> Option<Command> {
        self.commands.get(number.checked_sub(1)?).copied()
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: the menu is valid and no longer shown.
        unsafe {
            let _ = DestroyMenu(self.handle);
        }
    }
}

/// Adds a line that only shows information. It is not disabled, because Windows
/// would make it gray and hard to read. The number 0 means that picking it does
/// nothing.
fn add_text(menu: HMENU, text: &str) -> Result<()> {
    append(menu, MF_STRING, 0, text)
}

fn add_separator(menu: HMENU) -> Result<()> {
    append(menu, MF_SEPARATOR, 0, "")
}

fn append(menu: HMENU, flags: MENU_ITEM_FLAGS, id: usize, text: &str) -> Result<()> {
    // SAFETY: the menu is valid, and Windows copies the text.
    unsafe { AppendMenuW(menu, flags, id, &HSTRING::from(text)) }
}

/// Cuts the text to the length Windows allows, with a zero at the end.
fn to_tooltip(text: &str) -> [u16; 128] {
    let mut tooltip = [0; 128];
    for (to, from) in tooltip[..127].iter_mut().zip(text.encode_utf16()) {
        *to = from;
    }
    tooltip
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_items_give_their_commands() {
        let mut menu = Menu::new().unwrap();
        menu.fill(&MenuContent {
            status: String::new(),
            days: Vec::new(),
            remind_minutes: 35,
            is_paused: false,
            starts_with_windows: true,
        })
        .unwrap();
        assert_eq!(menu.command(0), None);
        assert_eq!(menu.command(1), Some(Command::RemindEvery(30)));
        assert_eq!(menu.command(7), Some(Command::StartWithWindows(false)));
        assert_eq!(menu.command(8), Some(Command::Quit));
        assert_eq!(menu.command(9), None);
    }

    #[test]
    fn a_long_tooltip_ends_in_a_zero() {
        assert_eq!(to_tooltip(&"a".repeat(200))[126..], [u16::from(b'a'), 0]);
    }
}

//! Connects the signals, the rules, and the ui.

use std::time::Duration;

use windows::{
    Win32::{
        System::SystemInformation::GetLocalTime,
        UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, MSG, SetTimer, TranslateMessage, WM_TIMER,
        },
    },
    core::{Error, Result},
};

use crate::{
    rules::{
        call::CallSound,
        popup::PopupTime,
        timer::{Activity, Event, Timer},
    },
    signals::Signals,
    ui::popup::{Button, Content, Popup},
};

const TICK_MILLISECONDS: u32 = 1000;

struct App {
    /// The time of the latest tick.
    now: Duration,
    timer: Timer,
    call_sound: CallSound,
    popup: Popup,
    /// Set while the popup is on the screen.
    popup_time: Option<PopupTime>,
    last_signals: String,
}

/// Runs until the app is closed.
pub fn run(remind_after: Duration) -> Result<()> {
    let mut app = App::new(remind_after)?;
    // SAFETY: a plain message loop. The timer has no window, so its messages
    // arrive here and nowhere else.
    unsafe {
        if SetTimer(None, 0, TICK_MILLISECONDS, None) == 0 {
            return Err(Error::from_thread());
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if message.message == WM_TIMER && message.hwnd.is_invalid() {
                app.tick()?;
                continue;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
            if let Some(button) = app.popup.take_click() {
                app.click(button);
            }
        }
    }
    Ok(())
}

impl App {
    fn new(remind_after: Duration) -> Result<Self> {
        let now = Signals::read()?.now;
        Ok(Self {
            now,
            timer: Timer::new(now, remind_after),
            call_sound: CallSound::default(),
            popup: Popup::new()?,
            popup_time: None,
            last_signals: String::new(),
        })
    }

    fn tick(&mut self) -> Result<()> {
        let signals = Signals::read()?;
        self.now = signals.now;
        self.log_signals(&signals);

        let was_away = self.timer.sitting_time(self.now).is_none();
        let activity = self.activity(&signals);
        match self.timer.tick(activity) {
            Some(Event::Remind) => {
                log("Reminder.");
                self.popup_time = Some(PopupTime::new(self.now));
            }
            Some(Event::SittingEnded { start, end }) => self.end_sitting(start, end),
            None if was_away && self.timer.sitting_time(self.now).is_some() => {
                log("Welcome back. Counting from 0.");
            }
            None => {}
        }
        self.update_popup(signals.last_input);
        Ok(())
    }

    fn activity(&mut self, signals: &Signals) -> Activity {
        let muted_call = self
            .call_sound
            .is_call(signals.now, !signals.call_sound_apps.is_empty());
        Activity {
            now: signals.now,
            last_input: signals.last_input,
            media: signals.video_playing || !signals.microphone_apps.is_empty() || muted_call,
            locked: signals.locked,
        }
    }

    fn click(&mut self, button: Button) {
        match button {
            Button::Snooze => {
                log("Reminding again in 10 minutes.");
                self.timer.snooze(self.now);
            }
            Button::GotUp => {
                if let Some(Event::SittingEnded { start, end }) = self.timer.got_up(self.now) {
                    self.end_sitting(start, end);
                }
            }
        }
        self.close_popup();
    }

    fn end_sitting(&mut self, start: Duration, end: Duration) {
        let minutes = whole_minutes(end.saturating_sub(start));
        log(&format!("Break. You sat for {minutes} min."));
        self.close_popup();
    }

    /// Shows the latest facts on the popup, or hides it when its time is over.
    fn update_popup(&mut self, last_input: Duration) {
        let Some(popup_time) = &mut self.popup_time else {
            return;
        };
        if popup_time.is_over(self.now, last_input) {
            self.close_popup();
            return;
        }
        let sitting_time = self.timer.sitting_time(self.now).unwrap_or_default();
        self.popup.show(Content {
            minutes: whole_minutes(sitting_time),
            offer_got_up: self.timer.may_have_got_up(self.now),
        });
    }

    fn close_popup(&mut self) {
        self.popup_time = None;
        self.popup.hide();
    }

    /// Prints the signals when they change.
    fn log_signals(&mut self, signals: &Signals) {
        let line = signals.to_string();
        if line != self.last_signals {
            log(&line);
            self.last_signals = line;
        }
    }
}

fn whole_minutes(time: Duration) -> u64 {
    time.as_secs() / 60
}

fn log(text: &str) {
    // SAFETY: GetLocalTime has no preconditions.
    let now = unsafe { GetLocalTime() };
    println!(
        "{:02}:{:02}:{:02}  {text}",
        now.wHour, now.wMinute, now.wSecond
    );
}

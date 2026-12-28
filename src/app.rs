//! Connects the signals, the rules, the ui, and the storage.

use std::time::Duration;

use windows::{
    Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, SetTimer, TranslateMessage, WM_TIMER,
    },
    core::{Error, Result},
};

use crate::{
    clock::{LocalTime, weekday},
    rules::{
        history::{History, Moment},
        popup::PopupTime,
        steady::Steady,
        timer::{Activity, Event, Timer},
    },
    signals::Signals,
    startup,
    storage::Storage,
    ui::{
        popup::{Button, Popup},
        tray::{Command, MenuContent, Tray},
    },
};

const DEFAULT_REMIND_MINUTES: u64 = 35;
const TICK_MILLISECONDS: u32 = 1000;
const SAVE_EVERY: Duration = Duration::from_secs(60);
const ONE_HOUR: Duration = Duration::from_secs(60 * 60);
const ONE_DAY: Duration = Duration::from_secs(24 * 60 * 60);

struct App {
    /// The time of the latest tick.
    now: Duration,
    remind_minutes: u64,
    timer: Timer,
    /// Tells a muted call from a notification sound.
    call_sound: Steady,
    /// Some apps keep the screen on for a second with no video.
    video: Steady,
    /// Finished sittings. The current one is added when it is needed.
    history: History,
    last_save: Duration,
    storage: Storage,
    popup: Popup,
    /// Set while the popup is on the screen.
    popup_time: Option<PopupTime>,
    tray: Tray,
    last_signals: String,
}

/// Runs until the user quits. `remind_minutes` replaces the saved setting.
pub fn run(remind_minutes: Option<u64>) -> Result<()> {
    let mut app = App::new(remind_minutes)?;
    // SAFETY: a plain message loop. The timer has no window, so its messages
    // arrive here and nowhere else.
    unsafe {
        if SetTimer(None, 0, TICK_MILLISECONDS, None) == 0 {
            return Err(Error::from_thread());
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if message.message == WM_TIMER && message.hwnd.is_invalid() {
                app.tick();
                continue;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
            if let Some(button) = app.popup.take_click() {
                app.click(button);
            }
            if let Some(position) = app.tray.take_click()
                && app.open_menu(position)? == Some(Command::Quit)
            {
                break;
            }
        }
    }
    app.save_history();
    app.log("Quit.");
    Ok(())
}

impl App {
    fn new(remind_minutes: Option<u64>) -> Result<Self> {
        let storage = Storage::open().map_err(Error::from)?;
        let remind_minutes = remind_minutes
            .or_else(|| storage.load_remind_minutes())
            .unwrap_or(DEFAULT_REMIND_MINUTES);
        let now = Signals::read()?.now;
        let app = Self {
            now,
            remind_minutes,
            timer: Timer::new(now, minutes(remind_minutes)),
            call_sound: Steady::default(),
            video: Steady::default(),
            history: History::new(storage.load_history()),
            last_save: now,
            storage,
            popup: Popup::new()?,
            popup_time: None,
            tray: Tray::new("DeskWell")?,
            last_signals: String::new(),
        };
        app.log(&format!(
            "Started. Reminding after {remind_minutes} min of sitting."
        ));
        Ok(app)
    }

    fn tick(&mut self) {
        let signals = match Signals::read() {
            Ok(signals) => signals,
            Err(error) => return self.log_signals(format!("Cannot read signals: {error}")),
        };
        self.now = signals.now;
        self.log_signals(signals.to_string());

        let was_away = self.timer.sitting_time(self.now).is_none();
        let activity = self.activity(&signals);
        match self.timer.tick(activity) {
            Some(Event::Remind) => {
                self.log("Reminder.");
                self.popup_time = Some(PopupTime::new(self.now));
            }
            Some(Event::SittingEnded { start, end }) => self.end_sitting(start, end),
            None if was_away && self.timer.sitting_time(self.now).is_some() => {
                self.log("Back. Counting from 0.");
            }
            None => {}
        }
        self.update_popup(signals.last_input);
        self.tray
            .set_tooltip(&format!("DeskWell: {}", self.status()));
        if self.now.saturating_sub(self.last_save) >= SAVE_EVERY {
            self.save_history();
        }
    }

    fn activity(&mut self, signals: &Signals) -> Activity {
        let muted_call = self
            .call_sound
            .is_steady(signals.now, !signals.call_sound_apps.is_empty());
        let video = self.video.is_steady(signals.now, signals.video_playing);
        Activity {
            now: signals.now,
            last_input: signals.last_input,
            media: video || !signals.microphone_apps.is_empty() || muted_call,
            locked: signals.locked,
        }
    }

    fn end_sitting(&mut self, start: Duration, end: Duration) {
        let sat_for = whole_minutes(end.saturating_sub(start));
        self.log(&format!("Break. Sat for {sat_for} min."));
        self.history.add(start, end, self.moment());
        self.save_history();
        self.close_popup();
    }

    /// A click on a button of the popup.
    fn click(&mut self, button: Button) {
        match button {
            Button::Snooze => {
                self.log("Clicked: in 10 minutes.");
                self.timer.snooze(self.now);
            }
            Button::GotUp => {
                self.log("Clicked: I got up.");
                if let Some(Event::SittingEnded { start, end }) = self.timer.got_up(self.now) {
                    self.end_sitting(start, end);
                }
            }
        }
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
        let is_new = self.popup.show(whole_minutes(sitting_time));
        if is_new && self.popup.is_covered() {
            self.log("Popup shown, but another window covers it.");
        } else if is_new {
            self.log("Popup shown.");
        }
    }

    fn close_popup(&mut self) {
        if self.popup_time.take().is_some() {
            self.popup.hide();
            self.log("Popup hidden.");
        }
    }

    /// Shows the tray menu and does what the user picks.
    fn open_menu(&mut self, position: (i32, i32)) -> Result<Option<Command>> {
        let content = MenuContent {
            status: self.status(),
            days: self.days_text(),
            remind_minutes: self.remind_minutes,
            is_paused: self.timer.pause_left(self.now).is_some(),
            starts_with_windows: startup::is_enabled(),
        };
        let command = self.tray.show_menu(position, &content)?;
        if let Some(command) = command {
            self.log(&format!("Picked: {command:?}."));
            self.run_command(command);
        }
        Ok(command)
    }

    fn run_command(&mut self, command: Command) {
        match command {
            Command::RemindEvery(remind_minutes) => {
                self.remind_minutes = remind_minutes;
                self.timer.set_remind_after(minutes(remind_minutes));
                if let Err(error) = self.storage.save_remind_minutes(remind_minutes) {
                    self.log(&format!("Cannot save the settings: {error}"));
                }
            }
            Command::PauseOneHour => self.pause(ONE_HOUR),
            Command::PauseToday => {
                self.pause(ONE_DAY.saturating_sub(LocalTime::now().time_of_day));
            }
            Command::Resume => self.timer.resume(),
            Command::StartWithWindows(enabled) => {
                if let Err(error) = startup::set_enabled(enabled) {
                    self.log(&format!("Cannot change Start with Windows: {error}"));
                }
            }
            Command::Quit => {}
        }
    }

    fn pause(&mut self, time: Duration) {
        self.timer.pause(self.now + time);
        self.close_popup();
    }

    /// Such as "Sitting for 22 min".
    fn status(&self) -> String {
        let sitting = match self.timer.sitting_time(self.now) {
            Some(time) => format!("Sitting for {}", time_text(time)),
            None => "On a break".to_string(),
        };
        match self.timer.pause_left(self.now) {
            // Rounded up, so it never says 0 min while still paused.
            Some(left) => format!(
                "{sitting}, paused for {}",
                time_text(left + Duration::from_secs(59))
            ),
            None => sitting,
        }
    }

    /// The name and the sitting time of each of the last 7 days.
    fn days_text(&self) -> Vec<(String, String)> {
        let today = self.moment().day;
        self.full_history()
            .last_days(today)
            .map(|(day, time)| {
                let name = if day == today { "Today" } else { weekday(day) };
                (name.to_string(), time_text(time))
            })
            .collect()
    }

    /// The history together with the current sitting.
    fn full_history(&self) -> History {
        let mut history = self.history.clone();
        if let Some((start, end)) = self.timer.current_sitting() {
            history.add(start, end, self.moment());
        }
        history
    }

    fn save_history(&mut self) {
        self.last_save = self.now;
        if let Err(error) = self.storage.save_history(self.full_history().days()) {
            self.log(&format!("Cannot save the history: {error}"));
        }
    }

    fn moment(&self) -> Moment {
        let time = LocalTime::now();
        Moment {
            now: self.now,
            day: time.day,
            time_of_day: time.time_of_day,
        }
    }

    /// Logs the signals when they change.
    fn log_signals(&mut self, line: String) {
        if line != self.last_signals {
            self.log(&line);
            self.last_signals = line;
        }
    }

    fn log(&self, text: &str) {
        let time = LocalTime::now();
        println!("{}  {text}", time.time_text());
        if let Err(error) = self.storage.log(time, text) {
            println!("Cannot write the log: {error}");
        }
    }
}

fn minutes(count: u64) -> Duration {
    Duration::from_secs(count * 60)
}

fn whole_minutes(time: Duration) -> u64 {
    time.as_secs() / 60
}

/// Such as `22 min` or `6h 10m`.
fn time_text(time: Duration) -> String {
    let minutes = whole_minutes(time);
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{}h {:02}m", minutes / 60, minutes % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_times_the_short_way() {
        assert_eq!(time_text(minutes(22)), "22 min");
        assert_eq!(time_text(minutes(365)), "6h 05m");
    }
}

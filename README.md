# DeskWell

![Platform: Windows](https://img.shields.io/badge/platform-Windows-0078D4)
![Built with Rust](https://img.shields.io/badge/built%20with-Rust-B7410E)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

A lightweight Windows tray app that notices when you have been sitting at your PC for too long and reminds you to take a walk.

> [!NOTE]
> DeskWell is new, and its time limits are still being tuned. If it gets something wrong, please [open an issue](../../issues).

## Why DeskWell?

Most break reminders are plain timers. They go off even when you have already left your desk, so they are easy to ignore.

DeskWell works out whether you are really at your PC, and only counts that time.

## Features

- **Counts real sitting time.** It looks for mouse and keyboard input, calls, and video, so watching a film still counts as sitting.
- **Notices your breaks.** The timer starts again when you lock your PC or walk away.
- **Reminds you gently.** A small popup appears after 35 minutes, and comes back until you take a break. You can change the time.
- **Shows your sitting history.** See how many hours you sat each day over the last 7 days.
- **Stays out of the way.** It lives in the system tray, and its popup is hidden when you share your screen.
- **Stays light.** It is a small native app, designed to use very little memory and CPU.

## Installation

1. Download `DeskWell-Setup` from the [latest release](../../releases/latest).
2. Open the file. It needs Windows 10 or 11 (64-bit) and no admin rights.
3. Click the DeskWell icon next to the clock to open the menu.

Windows may show "Windows protected your PC", because the installer is not signed yet. Click **More info**, then **Run anyway**.

To update, install the newer version the same way. Your settings and history are kept.

## Building from source

You need Windows and [Rust](https://rustup.rs) with the MSVC toolchain.

```powershell
git clone https://github.com/khorshedsadhin/deskwell.git
cd deskwell
cargo run
```

This also shows a log in the terminal. To see a reminder after 1 minute instead of 35, run `cargo run -- 1`.

To install your build and start it without a terminal:

```powershell
cargo install --path . --locked
deskwell
```

DeskWell then lives next to the clock. Click its icon to open the menu.

## Privacy

- Your data stays on your PC, in `%LOCALAPPDATA%\DeskWell`. DeskWell sends nothing over the network.
- DeskWell only checks which apps are using the microphone or playing call sound. It never listens to the sound.
- During the first 7 days, DeskWell keeps a small log on your PC to help tune its time limits. It contains times, detected activity, and the names of call apps.

## Why 35 minutes?

Small studies favor a break about every 30 minutes, but no exact safe limit is known. DeskWell uses 35 minutes by default, so reminders do not come too often.

- [Columbia University trial, 2023](https://www.cuimc.columbia.edu/node/25711): among 11 adults, walking for 5 minutes every 30 minutes was the only pattern tested that significantly lowered both blood sugar and blood pressure.
- [REGARDS study, 2017](https://www.cuimc.columbia.edu/news/long-sitting-periods-may-be-just-harmful-daily-total): among 7,985 adults over 45, those who mostly sat for less than 30 minutes at a time had the lowest risk of death. This shows a link, not a cause.
- [WHO evidence review, 2020](https://link.springer.com/10.1186/s12966-020-01044-0): there is not enough evidence to set an exact break frequency.

DeskWell is a reminder tool, not medical advice.

## Contributing

Ideas and bug reports are welcome. Please [open an issue](../../issues) to start a discussion.

| Path | What it does |
|---|---|
| `src/main.rs` | Starts the app |
| `src/app.rs` | Connects the other parts |
| `src/signals/` | Detects input, calls, video, and the lock screen |
| `src/rules/` | Decides what counts as a break and when to remind. No Windows code |
| `src/ui/` | The reminder popup and the tray menu |
| `src/storage.rs` | Saves the settings, the history, and the log |

Before you open a pull request, run the same checks as CI:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## License

DeskWell is available under the [MIT License](LICENSE).

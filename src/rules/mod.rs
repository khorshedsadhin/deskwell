//! Rules decide what should happen, such as when to show a reminder.
//!
//! There is no Windows code here. The time and the activity come in as plain
//! values, so hours of sitting can be tested in milliseconds.

pub mod history;
pub mod popup;
pub mod steady;
pub mod timer;

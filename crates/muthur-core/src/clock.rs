//! The time on this machine, as the interfaces show it.

use chrono::Local;

/// "2026.12.30" and "17:15:23", in the machine's time zone.
pub fn date_and_time() -> (String, String) {
    let now = Local::now();
    (
        now.format("%Y.%m.%d").to_string(),
        now.format("%H:%M:%S").to_string(),
    )
}

//! Numbers as text. The same rules as src/core/metrics.ts in the interface.

/// Human-readable size: "512 B", "12 KiB", "340 MiB", "6.2 GiB".
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let value = bytes as f64;
    if value >= KIB * KIB * KIB {
        format!("{:.1} GiB", value / (KIB * KIB * KIB))
    } else if value >= KIB * KIB {
        format!("{} MiB", (value / (KIB * KIB)).round())
    } else if value >= KIB {
        format!("{} KiB", (value / KIB).round())
    } else {
        format!("{bytes} B")
    }
}

/// Transfer rate: "0 B/s", "48 KiB/s", "1.4 MiB/s".
pub fn format_rate(bytes_per_second: u64) -> String {
    const KIB: f64 = 1024.0;
    let value = bytes_per_second as f64;
    if value >= KIB * KIB {
        format!("{:.1} MiB/s", value / (KIB * KIB))
    } else if value >= KIB {
        format!("{} KiB/s", (value / KIB).round())
    } else {
        format!("{bytes_per_second} B/s")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusLevel {
    Ok,
    Warn,
    Danger,
}

/// Grades a usage percentage for colour: fine below `warn_at`, worth a look
/// from there, dangerous from `danger_at`. Thresholds in the wrong order are
/// swapped, and a value that is not a number is fine.
pub fn status_level(percent: f32, warn_at: f32, danger_at: f32) -> StatusLevel {
    let (low, high) = (warn_at.min(danger_at), warn_at.max(danger_at));
    if percent >= high {
        StatusLevel::Danger
    } else if percent >= low {
        StatusLevel::Warn
    } else {
        StatusLevel::Ok
    }
}

/// Number of lit dots in a grid of `dots` when `percent` of something is used.
pub fn lit_dot_count(percent: f32, dots: usize) -> usize {
    let share = if percent.is_finite() {
        (percent / 100.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (share * dots as f32).round() as usize
}

/// "3d 4h 5m", "4h 5m" or "5m".
pub fn format_uptime(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86400, seconds % 86400 / 3600, seconds % 3600 / 60);
    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_times_are_readable() {
        for (bytes, text) in [
            (0, "0 B"),
            (1023, "1023 B"),
            (12 * 1024, "12 KiB"),
            (340 << 20, "340 MiB"),
            ((6 << 30) + (205 << 20), "6.2 GiB"),
        ] {
            assert_eq!(format_bytes(bytes), text);
        }
        for (seconds, text) in [(59, "0m"), (3661, "1h 1m"), (90061, "1d 1h 1m")] {
            assert_eq!(format_uptime(seconds), text);
        }
        for (rate, text) in [
            (0, "0 B/s"),
            (48 * 1024, "48 KiB/s"),
            (1_468_006, "1.4 MiB/s"),
        ] {
            assert_eq!(format_rate(rate), text);
        }
    }

    #[test]
    fn usage_lights_its_share_of_a_dot_grid() {
        assert_eq!(lit_dot_count(0.0, 320), 0);
        assert_eq!(lit_dot_count(50.0, 320), 160);
        assert_eq!(lit_dot_count(100.0, 320), 320);
        assert_eq!(lit_dot_count(250.0, 84), 84);
        assert_eq!(lit_dot_count(f32::NAN, 84), 0);
    }

    #[test]
    fn usage_is_graded_at_the_thresholds() {
        use StatusLevel::{Danger, Ok, Warn};
        for (percent, level) in [
            (0.0, Ok),
            (69.9, Ok),
            (70.0, Warn),
            (89.9, Warn),
            (90.0, Danger),
            (f32::NAN, Ok),
            (-5.0, Ok),
        ] {
            assert_eq!(status_level(percent, 70.0, 90.0), level, "{percent}");
        }
        assert_eq!(status_level(50.0, 60.0, 40.0), Warn, "swapped thresholds");
    }
}

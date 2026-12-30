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
    }
}

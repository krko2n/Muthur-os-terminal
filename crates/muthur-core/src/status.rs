//! `muthur status`: this machine in a few lines.

use crate::doctor::{terminal_only_ready, Machine};
use crate::metrics::{format_bytes, format_uptime};
use std::fs;

fn proc(name: &str) -> String {
    fs::read_to_string(format!("/proc/{name}")).unwrap_or_default()
}

/// The name of this machine.
pub fn hostname() -> String {
    proc("sys/kernel/hostname").trim().to_string()
}

/// A value of /proc/meminfo in bytes.
fn memory(meminfo: &str, name: &str) -> u64 {
    meminfo
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
        .and_then(|value| value.split_whitespace().next()?.parse::<u64>().ok())
        .unwrap_or(0)
        * 1024
}

/// The names other tools and the desktop interface use for processors.
fn arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "ia32",
        other => other,
    }
}

pub fn render_status() -> String {
    let meminfo = proc("meminfo");
    let total = memory(&meminfo, "MemTotal");
    let used = total.saturating_sub(memory(&meminfo, "MemAvailable"));
    let percent = if total == 0 {
        0.0
    } else {
        (used as f64 / total as f64 * 1000.0).round() / 10.0
    };
    let uptime = proc("uptime");
    let uptime = uptime
        .split('.')
        .next()
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(0);
    let load = proc("loadavg");
    let load: Vec<&str> = load.split(' ').take(3).collect();
    let ready = terminal_only_ready(&Machine::detect().check());

    [
        "Muthur status".to_string(),
        String::new(),
        "Mode: terminal-only".to_string(),
        format!("Terminal-only ready: {}", if ready { "yes" } else { "no" }),
        format!("Host: {}", hostname()),
        format!("Platform: {} {}", std::env::consts::OS, arch()),
        format!("Uptime: {}", format_uptime(uptime)),
        format!(
            "Memory: {} / {} ({percent}%)",
            format_bytes(used),
            format_bytes(total)
        ),
        format!("Load average: {}", load.join(", ")),
        String::new(),
        "Notes:".to_string(),
        "  - GUI is not required for this status check.".to_string(),
        "  - AI, cloud, and network access are not required.".to_string(),
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::memory;

    #[test]
    fn memory_is_read_by_its_exact_name() {
        let meminfo = "MemTotal:       16000 kB\nMemFree:  1 kB\nMemAvailable:    8000 kB\n";
        assert_eq!(memory(meminfo, "MemTotal"), 16000 * 1024);
        assert_eq!(memory(meminfo, "MemAvailable"), 8000 * 1024);
        assert_eq!(memory(meminfo, "Mem"), 0);
    }
}

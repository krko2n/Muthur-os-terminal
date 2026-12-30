use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use sysinfo::{
    CpuRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind, RefreshKind, System,
};

#[cfg(target_os = "linux")]
use std::fs;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryInfo {
    pub present: bool,
    pub percent: u8,
    pub charging: bool,
    pub time_remaining: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SystemStats {
    pub cpu_usage: f32,
    pub memory_used: u64,
    pub memory_total: u64,
    pub memory_percent: f32,
    pub processes: Vec<ProcessInfo>,
    pub network: NetworkStats,
    pub disk: Vec<DiskInfo>,
    pub uptime: u64,
    pub battery: Option<BatteryInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_usage: f32,
    pub memory: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NetworkStats {
    pub received: u64,
    pub transmitted: u64,
    pub rx_speed: u64,
    pub tx_speed: u64,
    /// The interfaces these numbers count.
    #[serde(default)]
    pub interfaces: Vec<NetworkInterface>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NetworkInterface {
    pub name: String,
    /// Its address on the network, when it has one.
    pub address: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskInfo {
    pub name: String,
    pub mount_point: String,
    pub total: u64,
    pub available: u64,
    pub used_percent: f32,
}

pub struct SystemMonitor {
    stats: Arc<RwLock<SystemStats>>,
}

/// How often the panels get new numbers.
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(3);

/// Bytes counted over `elapsed`, as bytes per second.
fn per_second(bytes: u64, elapsed: Duration) -> u64 {
    let seconds = elapsed.as_secs_f64();
    if seconds <= 0.0 {
        return 0;
    }
    (bytes as f64 / seconds).round() as u64
}

/// Interfaces that carry real traffic. Bridges, containers and VPNs repeat the
/// bytes of the card underneath, so they only count when there is no card.
fn counted_interfaces<'a>(names: &[&'a str], is_hardware: impl Fn(&str) -> bool) -> Vec<&'a str> {
    let external: Vec<&str> = names.iter().copied().filter(|name| *name != "lo").collect();
    let hardware: Vec<&str> = external
        .iter()
        .copied()
        .filter(|name| is_hardware(name))
        .collect();
    if hardware.is_empty() {
        external
    } else {
        hardware
    }
}

/// The address to show for an interface: IPv4 before IPv6, and never one
/// that only works on the link itself or on this machine.
fn shown_address(addresses: &[IpAddr]) -> Option<String> {
    let usable = |address: &&IpAddr| match address {
        IpAddr::V4(v4) => !v4.is_loopback() && !v4.is_link_local(),
        IpAddr::V6(v6) => !v6.is_loopback() && (v6.segments()[0] & 0xffc0) != 0xfe80,
    };
    let mut usable: Vec<&IpAddr> = addresses.iter().filter(usable).collect();
    usable.sort_by_key(|address| address.is_ipv6());
    usable.first().map(|address| address.to_string())
}

/// One entry per volume: btrfs subvolumes and bind mounts list the same device
/// many times, and pseudo filesystems have no size at all.
fn unique_volumes(mut disks: Vec<DiskInfo>) -> Vec<DiskInfo> {
    disks.retain(|disk| disk.total > 0);
    disks.sort_by(|a, b| {
        (a.mount_point.len(), &a.mount_point).cmp(&(b.mount_point.len(), &b.mount_point))
    });
    let mut seen = std::collections::HashSet::new();
    disks.retain(|disk| seen.insert((disk.name.clone(), disk.total)));
    disks
}

fn percent(part: u64, total: u64) -> f32 {
    if total == 0 {
        return 0.0;
    }
    (part as f64 / total as f64 * 100.0) as f32
}

impl Default for SystemMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemMonitor {
    pub fn new() -> Self {
        let stats = Arc::new(RwLock::new(SystemStats::default()));
        let shared = stats.clone();
        std::thread::spawn(move || Self::watch(&shared));
        SystemMonitor { stats }
    }

    fn watch(shared: &RwLock<SystemStats>) {
        let process_kind = ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .without_tasks();
        let kind = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
            .with_memory(MemoryRefreshKind::everything())
            .with_processes(process_kind);
        let mut sys = System::new_with_specifics(kind);
        let mut networks = Networks::new_with_refreshed_list();
        let mut last_network_read = Instant::now();
        // CPU load is a difference between two readings.
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);

        loop {
            sys.refresh_specifics(kind);
            networks.refresh(false);
            let elapsed = last_network_read.elapsed();
            last_network_read = Instant::now();

            // Per-process load comes as a share of one core; the panel shows a
            // share of the whole machine, like the CPU number above it.
            let cores = sys.cpus().len().max(1) as f32;
            let mut processes: Vec<ProcessInfo> = sys
                .processes()
                .iter()
                .filter(|(_, process)| process.thread_kind().is_none())
                .map(|(pid, process)| ProcessInfo {
                    pid: pid.as_u32(),
                    name: process.name().to_string_lossy().to_string(),
                    cpu_usage: process.cpu_usage() / cores,
                    memory: process.memory(),
                })
                .collect();
            processes.sort_by(|a, b| {
                b.cpu_usage
                    .total_cmp(&a.cpu_usage)
                    .then(b.memory.cmp(&a.memory))
            });
            processes.truncate(12);

            let names: Vec<&str> = networks.keys().map(String::as_str).collect();
            let counted = counted_interfaces(&names, |name| {
                std::path::Path::new(&format!("/sys/class/net/{name}/device")).exists()
            });
            let mut network = NetworkStats::default();
            for name in counted {
                if let Some(data) = networks.get(name) {
                    network.received += data.total_received();
                    network.transmitted += data.total_transmitted();
                    network.rx_speed += per_second(data.received(), elapsed);
                    network.tx_speed += per_second(data.transmitted(), elapsed);
                    let addresses: Vec<IpAddr> =
                        data.ip_networks().iter().map(|ip| ip.addr).collect();
                    network.interfaces.push(NetworkInterface {
                        name: name.to_string(),
                        address: shown_address(&addresses),
                    });
                }
            }
            network.interfaces.sort_by(|a, b| a.name.cmp(&b.name));

            let disk = unique_volumes(
                Disks::new_with_refreshed_list()
                    .iter()
                    .map(|disk| {
                        let total = disk.total_space();
                        let available = disk.available_space();
                        DiskInfo {
                            name: disk.name().to_string_lossy().to_string(),
                            mount_point: disk.mount_point().to_string_lossy().to_string(),
                            total,
                            available,
                            used_percent: percent(total.saturating_sub(available), total),
                        }
                    })
                    .collect(),
            );

            let next = SystemStats {
                cpu_usage: sys.global_cpu_usage(),
                memory_used: sys.used_memory(),
                memory_total: sys.total_memory(),
                memory_percent: percent(sys.used_memory(), sys.total_memory()),
                processes,
                network,
                disk,
                uptime: System::uptime(),
                battery: Self::get_battery_info(),
            };
            if let Ok(mut stats) = shared.write() {
                *stats = next;
            }

            std::thread::sleep(REFRESH_INTERVAL);
        }
    }

    pub fn get_stats(&self) -> SystemStats {
        self.stats.read().map(|s| s.clone()).unwrap_or_default()
    }

    #[cfg(target_os = "linux")]
    fn get_battery_info() -> Option<BatteryInfo> {
        let base = "/sys/class/power_supply/BAT0";
        if !std::path::Path::new(base).exists() {
            let base1 = "/sys/class/power_supply/BAT1";
            if !std::path::Path::new(base1).exists() {
                return None;
            }
            return Self::read_battery(base1);
        }
        Self::read_battery(base)
    }

    #[cfg(target_os = "linux")]
    fn read_battery(base: &str) -> Option<BatteryInfo> {
        let capacity = fs::read_to_string(format!("{}/capacity", base))
            .ok()?
            .trim()
            .parse::<u8>()
            .ok()?;

        let status = fs::read_to_string(format!("{}/status", base))
            .unwrap_or_default()
            .trim()
            .to_string();

        let charging = status == "Charging" || status == "Full";

        Some(BatteryInfo {
            present: true,
            percent: capacity,
            charging,
            time_remaining: None,
        })
    }

    #[cfg(target_os = "windows")]
    fn get_battery_info() -> Option<BatteryInfo> {
        use std::process::Command;
        let output = Command::new("powershell")
            .args(["-NoProfile", "-Command",
                "Get-CimInstance Win32_Battery | Select-Object -First 1 | ForEach-Object { \"$($_.EstimatedChargeRemaining),$($_.BatteryStatus)\" }"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if text.is_empty() {
            return None;
        }
        let parts: Vec<&str> = text.split(',').collect();
        if parts.len() < 2 {
            return None;
        }
        let percent = parts[0].parse::<u8>().ok()?;
        let status = parts[1].parse::<u32>().unwrap_or(1);
        let charging = status == 2 || status == 6 || status == 7 || status == 8 || status == 9;
        Some(BatteryInfo {
            present: true,
            percent,
            charging,
            time_remaining: None,
        })
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    fn get_battery_info() -> Option<BatteryInfo> {
        None
    }
}

/// Maker, model and kind of machine, as the firmware reports them.
pub fn hardware_info() -> serde_json::Value {
    let read_dmi = |field: &str| -> String {
        std::fs::read_to_string(format!("/sys/devices/virtual/dmi/id/{}", field))
            .unwrap_or_default()
            .trim()
            .to_string()
    };

    let manufacturer = read_dmi("sys_vendor");
    let model = read_dmi("product_name");
    let chassis = read_dmi("chassis_type");

    let chassis_name = match chassis.as_str() {
        "1" => "Other",
        "" | "2" => "Unknown",
        "3" => "Desktop",
        "4" => "Low Profile Desktop",
        "5" => "Pizza Box",
        "6" => "Mini Tower",
        "7" => "Tower",
        "8" => "Portable",
        "9" => "Laptop",
        "10" => "Notebook",
        "11" => "Hand Held",
        "12" => "Docking Station",
        "13" => "All in One",
        "14" => "Sub Notebook",
        "15" => "Space-saving",
        "16" => "Lunch Box",
        "17" => "Main Server Chassis",
        "24" => "Sealed-case PC",
        "30" => "Tablet",
        "31" => "Convertible",
        "32" => "Detachable",
        _ => &chassis,
    };

    serde_json::json!({
        "manufacturer": if manufacturer.is_empty() { "Unknown".to_string() } else { manufacturer },
        "model": if model.is_empty() { "Unknown".to_string() } else { model },
        "chassis": chassis_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(name: &str, mount_point: &str, total: u64) -> DiskInfo {
        DiskInfo {
            name: name.into(),
            mount_point: mount_point.into(),
            total,
            available: total / 2,
            used_percent: 50.0,
        }
    }

    // The panel refreshes every three seconds; the bytes of all three used to
    // be shown as bytes per second.
    #[test]
    fn transfer_rates_are_per_second() {
        assert_eq!(per_second(3_000_000, Duration::from_secs(3)), 1_000_000);
        assert_eq!(per_second(500, Duration::from_millis(500)), 1000);
        assert_eq!(per_second(500, Duration::ZERO), 0);
    }

    #[test]
    fn virtual_interfaces_do_not_double_the_traffic() {
        let names = ["lo", "wlan0", "docker0", "veth12", "tun0"];
        assert_eq!(counted_interfaces(&names, |n| n == "wlan0"), ["wlan0"]);
        assert_eq!(counted_interfaces(&["lo", "eth0"], |_| false), ["eth0"]);
    }

    #[test]
    fn each_volume_is_listed_once_at_its_shortest_path() {
        let mounts: Vec<String> = unique_volumes(vec![
            disk("/dev/nvme0n1p2", "/home", 100),
            disk("/dev/nvme0n1p2", "/", 100),
            disk("/dev/nvme0n1p2", "/var/log", 100),
            disk("/dev/nvme0n1p1", "/boot", 10),
            disk("overlay", "/empty", 0),
        ])
        .into_iter()
        .map(|disk| disk.mount_point)
        .collect();
        assert_eq!(mounts, ["/", "/boot"]);
    }

    #[test]
    fn an_interface_shows_the_address_others_can_reach() {
        let parse = |list: &[&str]| -> Vec<IpAddr> {
            list.iter()
                .map(|address| address.parse().unwrap())
                .collect()
        };
        let both = parse(&["fe80::1", "2001:db8::7", "169.254.3.4", "192.168.1.20"]);
        assert_eq!(shown_address(&both).as_deref(), Some("192.168.1.20"));
        let only_v6 = parse(&["fe80::1", "2001:db8::7"]);
        assert_eq!(shown_address(&only_v6).as_deref(), Some("2001:db8::7"));
        assert_eq!(
            shown_address(&parse(&["127.0.0.1", "fe80::1", "::1"])),
            None
        );
    }

    // A volume without a size used to reach the interface as null and crash
    // the whole system panel.
    #[test]
    fn percentages_are_always_numbers() {
        assert_eq!(percent(1, 0), 0.0);
        assert_eq!(percent(1, 4), 25.0);
    }
}

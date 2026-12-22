//! Decides between hardware and safe (software) rendering before WebKit starts.

use serde::Serialize;
use std::ffi::OsString;
use std::sync::OnceLock;

/// Names virtual machines report as their hardware.
const VM_MARKERS: &[&str] = &[
    "virtualbox",
    "vmware",
    "qemu",
    "kvm",
    "bochs",
    "hyper-v",
    // Hyper-V. Not "microsoft corporation": that is also every Surface laptop.
    "virtual machine",
    "parallels",
    "xen",
    "bhyve",
];

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderProfile {
    /// Everything is drawn by the CPU; the interface drops costly effects.
    safe_render: bool,
    terminal_webgl: bool,
    /// Works around blank windows on Wayland but keeps the GPU in use.
    #[serde(skip)]
    avoid_dmabuf: bool,
    reason: String,
}

pub fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

/// What the decision depends on, gathered in one place so it can be tested.
#[derive(Default)]
struct Machine {
    force_hardware: bool,
    force_safe: bool,
    enable_webgl: bool,
    /// Vendor and product names from the firmware, lower case.
    hardware_names: Vec<String>,
    hypervisor_flag: bool,
    has_gpu: bool,
    wayland_only: bool,
}

impl Machine {
    fn detect() -> Self {
        let is_set = |name: &str| std::env::var(name).is_ok_and(|value| !value.trim().is_empty());
        let wayland = is_set("WAYLAND_DISPLAY")
            || std::env::var("XDG_SESSION_TYPE")
                .is_ok_and(|value| value.trim().eq_ignore_ascii_case("wayland"));
        let linux = cfg!(target_os = "linux");
        Machine {
            force_hardware: env_flag("MUTHUR_HARDWARE_RENDER"),
            force_safe: env_flag("MUTHUR_SAFE_RENDER"),
            enable_webgl: env_flag("MUTHUR_ENABLE_WEBGL"),
            hardware_names: [
                "sys_vendor",
                "product_name",
                "product_version",
                "board_vendor",
                "board_name",
                "bios_vendor",
            ]
            .iter()
            .filter_map(|field| {
                std::fs::read_to_string(format!("/sys/devices/virtual/dmi/id/{field}")).ok()
            })
            .map(|name| name.trim().to_ascii_lowercase())
            .collect(),
            hypervisor_flag: std::fs::read_to_string("/proc/cpuinfo")
                .is_ok_and(|info| info.contains("hypervisor")),
            has_gpu: !linux || has_render_node(),
            wayland_only: linux && wayland && !is_set("DISPLAY"),
        }
    }

    fn profile(&self) -> RenderProfile {
        let is_vm = self.hypervisor_flag
            || self
                .hardware_names
                .iter()
                .any(|name| VM_MARKERS.iter().any(|marker| name.contains(marker)));
        let (safe_render, reason) = if self.force_hardware {
            (false, "hardware rendering forced")
        } else if self.force_safe {
            (true, "safe rendering forced")
        } else if is_vm {
            (true, "virtual machine detected")
        } else if !self.has_gpu {
            (true, "no graphics card available")
        } else if self.wayland_only {
            (false, "hardware render profile for Wayland")
        } else {
            (false, "hardware render profile")
        };
        RenderProfile {
            safe_render,
            // WebKitGTK is not stable with the WebGL terminal renderer.
            terminal_webgl: self.enable_webgl || (!safe_render && !cfg!(target_os = "linux")),
            avoid_dmabuf: !safe_render && self.wayland_only,
            reason: reason.to_string(),
        }
    }
}

/// Without a render node there is no usable 3D; the boot session checks the same.
fn has_render_node() -> bool {
    std::fs::read_dir("/dev/dri").is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().starts_with("renderD"))
    })
}

fn build_render_profile() -> RenderProfile {
    Machine::detect().profile()
}

/// Variables this app overrides for its own window, with the user's values.
static OVERRIDDEN: OnceLock<Vec<(&'static str, Option<OsString>)>> = OnceLock::new();

/// What the user's environment held before startup changed it, so programs
/// started from MUTHUR's shell get it back.
pub fn overridden_env() -> &'static [(&'static str, Option<OsString>)] {
    OVERRIDDEN.get().map(Vec::as_slice).unwrap_or(&[])
}

pub fn apply_startup_render_profile() {
    let profile = build_render_profile();
    let changes: &[(&'static str, &str)] = if profile.safe_render {
        // WebKitGTK can blank or flash in VMs when GPU compositing paths are unstable.
        &[
            ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
            ("WEBKIT_DISABLE_COMPOSITING_MODE", "1"),
            ("LIBGL_ALWAYS_SOFTWARE", "1"),
            ("MUTHUR_RENDER_PROFILE", "safe"),
        ]
    } else if profile.avoid_dmabuf {
        &[
            ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
            ("MUTHUR_RENDER_PROFILE", "hardware"),
        ]
    } else {
        &[("MUTHUR_RENDER_PROFILE", "hardware")]
    };

    let _ = OVERRIDDEN.set(
        changes
            .iter()
            .map(|(name, _)| (*name, std::env::var_os(name)))
            .collect(),
    );
    for (name, value) in changes {
        std::env::set_var(name, value);
    }

    let name = if profile.safe_render {
        "safe"
    } else {
        "hardware"
    };
    eprintln!("MUTHUR render profile: {name} ({})", profile.reason);
}

#[tauri::command]
pub fn get_render_profile() -> RenderProfile {
    build_render_profile()
}

#[cfg(test)]
mod tests {
    use super::Machine;

    fn real(names: &[&str]) -> Machine {
        Machine {
            hardware_names: names.iter().map(|name| name.to_string()).collect(),
            has_gpu: true,
            ..Default::default()
        }
    }

    #[test]
    fn real_machines_keep_their_gpu() {
        for names in [
            &["lenovo", "20xw"][..],
            &["microsoft corporation", "surface laptop 5"],
            &[],
        ] {
            let profile = real(names).profile();
            assert!(!profile.safe_render, "{names:?}: {}", profile.reason);
            assert!(!profile.avoid_dmabuf);
        }
    }

    // MUTHUR as the boot session (cage) is Wayland only. Drawing everything on
    // the CPU there made typing lag by seconds on machines with a good GPU.
    #[test]
    fn a_wayland_session_uses_the_gpu_without_dmabuf() {
        let mut machine = real(&["framework"]);
        machine.wayland_only = true;
        let profile = machine.profile();
        assert!(!profile.safe_render && profile.avoid_dmabuf);
        machine.has_gpu = false;
        let profile = machine.profile();
        assert!(profile.safe_render && !profile.avoid_dmabuf);
    }

    #[test]
    fn virtual_machines_and_missing_gpus_draw_in_software() {
        assert!(real(&["innotek gmbh", "virtualbox"]).profile().safe_render);
        assert!(
            real(&["microsoft corporation", "virtual machine"])
                .profile()
                .safe_render
        );
        let mut hidden = real(&["unknown"]);
        hidden.hypervisor_flag = true;
        assert!(hidden.profile().safe_render);
        assert!(Machine::default().profile().safe_render, "no GPU");
    }

    #[test]
    fn the_user_has_the_last_word() {
        let machine = Machine {
            force_hardware: true,
            ..Default::default()
        };
        assert!(!machine.profile().safe_render);
        let mut machine = real(&["lenovo"]);
        machine.force_safe = true;
        assert!(machine.profile().safe_render);
    }
}

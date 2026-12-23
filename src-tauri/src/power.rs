//! Shut down, restart, or leave MUTHUR from the power screen.

use crate::appimage::system_command;

/// systemd first: only elogind's loginctl knows these verbs.
const TOOLS: [&str; 2] = ["systemctl", "loginctl"];

fn verb(action: &str) -> Option<&'static str> {
    match action {
        "poweroff" => Some("poweroff"),
        "reboot" => Some("reboot"),
        _ => None,
    }
}

/// The first tool that exists decides; its error message goes to the user.
fn run_first(tools: &[&str], verb: &str) -> Result<(), String> {
    for tool in tools {
        match system_command(tool).arg(verb).output() {
            Ok(output) if output.status.success() => return Ok(()),
            Ok(output) => {
                return Err(format!(
                    "{tool} {verb} failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("{tool}: {error}")),
        }
    }
    Err("No systemctl or loginctl on this system. Use: sudo shutdown now".to_string())
}

#[tauri::command]
pub async fn power_action(app: tauri::AppHandle, action: String) -> Result<(), String> {
    if action == "exit" {
        app.exit(0);
        return Ok(());
    }
    let verb = verb(&action).ok_or_else(|| format!("Unknown power action: {action}"))?;
    run_first(&TOOLS, verb)
}

#[cfg(test)]
mod tests {
    use super::{run_first, verb};

    #[test]
    fn only_known_actions_become_commands() {
        assert_eq!(verb("poweroff"), Some("poweroff"));
        assert_eq!(verb("reboot"), Some("reboot"));
        assert_eq!(verb("poweroff; rm -rf /"), None);
        assert_eq!(verb(""), None);
    }

    // `true` and `false` stand in for the real tools.
    #[test]
    fn a_missing_tool_is_skipped_and_a_refusal_is_reported() {
        assert_eq!(
            run_first(&["muthur-no-such-tool", "true"], "poweroff"),
            Ok(())
        );
        let refused = run_first(&["false", "true"], "poweroff").unwrap_err();
        assert!(refused.starts_with("false poweroff failed"), "{refused}");
        let missing = run_first(&["muthur-no-such-tool"], "poweroff").unwrap_err();
        assert!(missing.contains("sudo shutdown now"), "{missing}");
    }
}

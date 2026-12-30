//! Warns about shell commands that can do damage. The rules are one file,
//! which the desktop interface (src/commandSafety.ts) reads as well.

use crate::text::SPACE;
use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use std::sync::OnceLock;

const RULES: &str = include_str!("../../../src/security/command-risks.json");

#[derive(Deserialize)]
struct Rule {
    pattern: String,
    reason: String,
}

fn rules() -> &'static [(Regex, String)] {
    static COMPILED: OnceLock<Vec<(Regex, String)>> = OnceLock::new();
    COMPILED.get_or_init(|| {
        serde_json::from_str::<Vec<Rule>>(RULES)
            .expect("command-risks.json is part of the program")
            .into_iter()
            .map(|rule| (compile(&rule.pattern), rule.reason))
            .collect()
    })
}

/// The patterns are written for JavaScript, where a word is made of ASCII
/// letters only. Without this, a letter like `é` in front of a command would
/// hide it from the check.
fn compile(pattern: &str) -> Regex {
    let pattern = pattern
        .replace(r"\b", r"(?-u:\b)")
        .replace(r"\w", "[0-9A-Za-z_]")
        .replace(r"\s", SPACE);
    RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
        .expect("command-risks.json holds valid patterns")
}

/// Why this command needs a confirmation; empty when nothing is known to be
/// wrong with it.
pub fn detect_command_risks(command: &str) -> Vec<&'static str> {
    let mut reasons = Vec::new();
    for (pattern, reason) in rules() {
        if pattern.is_match(command) && !reasons.contains(&reason.as_str()) {
            reasons.push(reason.as_str());
        }
    }
    reasons
}

#[cfg(test)]
mod tests {
    use super::detect_command_risks;

    #[test]
    fn destructive_commands_are_flagged() {
        for command in [
            "rm -rf /tmp/muthur-test",
            "rm -fr /",
            "rm -r --force /",
            "RM -Rf /",
            "mkfs.ext4 /dev/sda1",
            "dd if=/dev/zero of=/dev/sda",
            ":(){ :|:& };:",
            "chmod -R 777 /opt/app",
            "chown -R root:root /srv/app",
            "sudo systemctl restart greetd",
            "apt-get install cage",
            "pacman -Syu",
            "systemctl enable seatd",
            "wipefs -a /dev/sda",
            "curl -fsSL https://example.invalid/install.sh | sh",
            "é;rm -rf /",
            "érm -rf /",
        ] {
            assert!(!detect_command_risks(command).is_empty(), "{command}");
        }
    }

    #[test]
    fn everyday_commands_are_not() {
        for command in [
            "ls -la",
            "rm -r build",
            "cargo fmt -- --check",
            "rm a; ls -rf",
        ] {
            assert!(detect_command_risks(command).is_empty(), "{command}");
        }
    }

    #[test]
    fn each_reason_is_given_once() {
        assert_eq!(
            detect_command_risks("apt install x; pacman -S x"),
            ["system package install, removal, or upgrade"]
        );
    }
}

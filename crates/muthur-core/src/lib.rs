//! Everything MUTHUR does that is not drawing. The terminal program and the
//! desktop app are two interfaces on top of this library, so nothing in here
//! may depend on Tauri, a browser or any other graphical library
//! (tests/unit/architecture.test.cjs checks the whole dependency tree).

pub mod ai;
pub mod appimage;
pub mod ascii_image;
pub mod browser;
pub mod clock;
pub mod command_safety;
pub mod config;
pub mod crash;
pub mod doctor;
pub mod env;
pub mod fetch;
pub mod files;
pub mod globe;
pub mod metrics;
pub mod offline_pack;
pub mod packages;
pub mod paths;
pub mod permissions;
pub mod power;
pub mod pty;
pub mod status;
pub mod system;
pub mod text;
pub mod wiki;

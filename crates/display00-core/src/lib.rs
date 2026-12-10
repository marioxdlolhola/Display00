//! Lógica compartida entre la app (Tauri) y el daemon `display00d`.

pub mod clamshell;
pub mod config;
pub mod ipc;
pub mod lid;
pub mod modes;
pub mod monitor;
pub mod profiles;
pub mod service;
pub mod settings;
pub mod takeover;
pub mod update;

pub use monitor::Monitor;

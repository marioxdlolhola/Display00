//! Lógica compartida entre la app (Tauri) y el daemon `display00d`.

pub mod clamshell;
pub mod config;
pub mod ipc;
pub mod lid;
pub mod monitor;
pub mod service;

pub use monitor::Monitor;

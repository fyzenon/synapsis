//! Synapsis — a clean-room Rust device control studio.
//!
//! The crate is split into a platform-neutral core (models, lighting engine,
//! macro engine, persistence), a driver layer (Razer HID/BLE protocol and
//! guarded transports), and an egui desktop application.

pub mod app;
pub mod clipper;
pub mod core;
pub mod crash;
pub mod loopback;
pub mod driver;
pub mod tray;
pub mod updater;
pub mod win_proc;

pub use app::SynapsisApp;

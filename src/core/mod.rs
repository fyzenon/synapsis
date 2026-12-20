//! Platform-neutral core of Synapsis.

pub mod catalog;
pub mod lighting;
pub mod macro_engine;
pub mod model;
pub mod state;

pub use catalog::{catalog, catalog_count, spec_for_pid};
pub use lighting::{
    apply_brightness, quick_frame, render_effect, render_studio_pixel, studio_frame,
};
pub use model::*;
pub use state::{AppData, LinkedGame, Profile, Store, UserSettings};

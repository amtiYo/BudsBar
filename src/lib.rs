#![cfg(windows)]

// The canvas, the taskbar and the colors are shared with TwinkleBar.
pub use barkit::{anim, gfx, neighbors, raster, shell, startup, theme, turn};

pub mod app;
pub mod forecast;
pub mod history;
pub mod icons;
pub mod lang;
pub mod link;
pub mod models;
pub mod radio;
pub mod refill;
pub mod report;
pub mod settings;
pub mod sound;
pub mod sources;
pub mod status;
pub mod ui;
pub mod update;
pub mod view;
pub mod wear;

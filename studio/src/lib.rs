//! LittleTracker Studio: the tracker UI, independent of the platform.
//!
//! The platform feeds key events and a millisecond clock, pulls audio with
//! [`app::Studio::render`], paints the 320x320 screen in horizontal bands
//! with [`app::Studio::paint`] and performs [`app::Job`]s (file I/O).
#![no_std]
#![forbid(unsafe_code)]

pub mod app;
pub mod fmt;
pub mod font;
pub mod gfx;
pub mod i18n;
pub mod input;
pub mod screens;
pub mod theme;
pub mod undo;
pub mod vis;

pub use app::{Job, JobResult, Screen, Settings, Studio};
pub use font::Face;
pub use gfx::{Band, H, W};
pub use input::{Key, KeyEvent};

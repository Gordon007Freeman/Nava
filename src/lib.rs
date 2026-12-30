//! Nava music player — core library (audio engine, library, configuration).
//!
//! The graphical application lives in `main.rs`; everything that can be tested
//! without a window is exposed from here.

pub mod audio;
pub mod config;
pub mod library;
pub mod platform;
pub mod ui;

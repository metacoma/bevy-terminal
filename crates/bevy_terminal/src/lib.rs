//! # bevy_terminal
//!
//! A Bevy plugin for embedding fully functional terminal emulators as entities
//! in 2D or 3D scenes. Backed by [`alacritty_terminal`] for VT100/xterm
//! emulation and a custom WGSL shader for single-draw-call GPU rendering.
//!
//! ## Quick Start
//!
//! ```no_run
//! use bevy::prelude::*;
//! use bevy_terminal::{BevyTerminalPlugin, SpawnTerminal};
//!
//! fn main() {
//!     App::new()
//!         .add_plugins(DefaultPlugins)
//!         .add_plugins(BevyTerminalPlugin)
//!         .add_systems(Startup, |mut writer: MessageWriter<SpawnTerminal>| {
//!             writer.write(SpawnTerminal::default());
//!         })
//!         .run();
//! }
//! ```
//!
//! ## Architecture
//!
//! Each terminal is a Bevy entity with a [`Material2d`](bevy::sprite_render::Material2d)
//! (or [`Material`](bevy::pbr::Material) for 3D). The fragment shader reads packed cell
//! data from a [`ShaderStorageBuffer`](bevy::render::storage::ShaderStorageBuffer) and
//! samples a glyph atlas texture, rendering the entire terminal in one draw call.
//!
//! The PTY backend runs on a separate thread per terminal, communicating via bounded
//! crossbeam channels. The main thread locks terminal state once per frame using
//! `try_lock_unfair` to avoid blocking the render loop.
//!
//! ## Modules
//!
//! - [`components`] -- ECS marker and data components for terminal entities
//! - [`config`] -- Configuration types for terminal instances and color themes
//! - [`error`] -- Error types for terminal operations
//! - [`events`] -- Messages for spawning terminals and receiving lifecycle events
//! - [`input`] -- Keyboard, mouse, clipboard, and focus management systems
//! - [`plugin`] -- The top-level [`BevyTerminalPlugin`] and [`TerminalSet`] ordering
//! - [`pty`] -- PTY backend, event bridge, and spawn/cleanup systems
//! - [`render`] -- Glyph atlas, materials, cell buffers, and GPU sync systems
//! - [`resize`] -- Window resize propagation to terminal dimensions

pub mod components;
pub mod config;
pub mod error;
pub mod events;
pub mod input;
pub mod plugin;
pub mod pty;
pub mod render;
pub mod resize;

pub use components::*;
pub use config::{DefaultTerminalConfig, TerminalConfig, TerminalTheme};
pub use error::TerminalError;
pub use events::{SpawnTerminal, TerminalEvent, TerminalInput};
pub use plugin::{BevyTerminalPlugin, TerminalCorePlugin, TerminalSet};

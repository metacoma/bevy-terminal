//! Minimal single-terminal demo used to verify the Bevy 0.19 port.
//!
//! Run from the repository root:
//!     cargo run -p bevy_terminal --example single_terminal
//!
//! The terminal fills the window (the resize system adjusts its grid), accepts
//! keyboard input, and supports mouse text selection / scrollback.

use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use bevy_terminal::{BevyTerminalPlugin, SpawnTerminal, TerminalConfig};

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "bevy_terminal -- single terminal".into(),
                        resolution: (1000u32, 700u32).into(),
                        ..default()
                    }),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").to_string(),
                    ..default()
                }),
        )
        .add_plugins(BevyTerminalPlugin)
        .add_systems(Startup, setup)
        .run();
}

fn setup(mut commands: Commands, mut spawn_writer: MessageWriter<SpawnTerminal>) {
    commands.spawn(Camera2d);

    spawn_writer.write(SpawnTerminal {
        config: TerminalConfig {
            cols: 80,
            rows: 24,
            ..default()
        },
        position: Vec3::ZERO,
    });
}

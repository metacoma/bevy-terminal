use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;

use crate::config::DefaultTerminalConfig;
use crate::events::{SpawnTerminal, TerminalEvent, TerminalInput};
use crate::pty::TerminalInstances;
use crate::render::material::TerminalMaterial;

/// System sets for ordering terminal systems.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum TerminalSet {
    /// Spawn terminals, drain backend events.
    Lifecycle,
    /// Extract terminal state from backend (lock Term once/frame).
    ExtractState,
    /// Process keyboard and mouse input.
    Input,
    /// Handle terminal resize.
    Resize,
    /// Sync cell data to GPU, update glyph cache.
    Render,
    /// Despawn dead terminals, join threads.
    Cleanup,
}

/// Top-level plugin that registers all terminal subsystems.
pub struct BevyTerminalPlugin;

impl Plugin for BevyTerminalPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            TerminalCorePlugin,
            TerminalRenderPlugin,
            TerminalInputPlugin,
        ));
    }
}

/// Core plugin: PTY management, event bridge, lifecycle.
struct TerminalCorePlugin;

impl Plugin for TerminalCorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DefaultTerminalConfig>()
            .init_resource::<TerminalInstances>()
            .add_message::<SpawnTerminal>()
            .add_message::<TerminalEvent>()
            .add_message::<TerminalInput>()
            .configure_sets(
                PreUpdate,
                (
                    TerminalSet::Lifecycle,
                    TerminalSet::ExtractState,
                )
                    .chain(),
            )
            .configure_sets(PostUpdate, TerminalSet::Cleanup)
            .add_systems(
                PreUpdate,
                (
                    crate::pty::spawn_terminal_system,
                    crate::pty::bridge::drain_terminal_events_system,
                )
                    .in_set(TerminalSet::Lifecycle),
            )
            .add_systems(
                PreUpdate,
                crate::pty::bridge::extract_terminal_state_system
                    .in_set(TerminalSet::ExtractState),
            )
            .add_systems(
                PostUpdate,
                crate::pty::terminal_cleanup_system
                    .in_set(TerminalSet::Cleanup),
            );
    }
}

/// Render plugin: glyph atlas, materials, GPU sync.
struct TerminalRenderPlugin;

impl Plugin for TerminalRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<TerminalMaterial>::default())
            .configure_sets(
                PostUpdate,
                TerminalSet::Render.before(TerminalSet::Cleanup),
            )
            .add_systems(Startup, crate::render::systems::setup_glyph_atlas)
            .add_systems(
                PostUpdate,
                (
                    crate::render::systems::setup_terminal_mesh,
                    crate::render::systems::sync_terminal_to_gpu,
                )
                    .chain()
                    .in_set(TerminalSet::Render),
            );
    }
}

/// Input plugin: keyboard, mouse, focus.
struct TerminalInputPlugin;

impl Plugin for TerminalInputPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(Update, TerminalSet::Input)
            .configure_sets(
                PostUpdate,
                TerminalSet::Resize.before(TerminalSet::Render),
            )
            .add_systems(
                Update,
                crate::input::keyboard_input_system
                    .in_set(TerminalSet::Input),
            );
    }
}

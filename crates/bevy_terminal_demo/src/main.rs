use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use bevy_terminal::{BevyTerminalPlugin, SpawnTerminal, Terminal, TerminalConfig, TerminalFocused};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "bevy-terminal demo".into(),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").to_string(),
                ..default()
            })
        )
        .add_plugins(BevyTerminalPlugin)
        .add_systems(Startup, setup)
        .add_systems(Update, auto_focus_terminal)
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

/// Auto-focus the first terminal that doesn't have focus yet.
fn auto_focus_terminal(
    unfocused: Query<Entity, (With<Terminal>, Without<TerminalFocused>)>,
    focused: Query<(), With<TerminalFocused>>,
    mut commands: Commands,
) {
    if !focused.is_empty() {
        return;
    }
    if let Some(entity) = unfocused.iter().next() {
        commands.entity(entity).insert(TerminalFocused);
    }
}

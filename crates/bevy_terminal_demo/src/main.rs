use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use bevy_terminal::{
    BevyTerminalPlugin, SpawnTerminal, Terminal, TerminalConfig, TerminalExited, TerminalFocused,
};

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
        .add_systems(Update, (auto_focus_terminal, handle_terminal_close))
        .run();
}

fn setup(mut commands: Commands, mut spawn_writer: MessageWriter<SpawnTerminal>) {
    commands.spawn(Camera2d);
    spawn_terminal(&mut spawn_writer);
}

fn spawn_terminal(writer: &mut MessageWriter<SpawnTerminal>) {
    writer.write(SpawnTerminal {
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

struct ClosingTerminal {
    timer: f32,
    duration: f32,
    entity: Entity,
}

/// Shrink-animate a closing terminal, then respawn a fresh one.
fn handle_terminal_close(
    exited_query: Query<Entity, (With<Terminal>, With<TerminalExited>)>,
    mut closing: Local<Option<ClosingTerminal>>,
    mut transform_query: Query<&mut Transform>,
    time: Res<Time>,
    mut commands: Commands,
    mut spawn_writer: MessageWriter<SpawnTerminal>,
) {
    // Detect exit — intercept before cleanup despawns it.
    if closing.is_none() {
        if let Some(entity) = exited_query.iter().next() {
            commands.entity(entity).remove::<TerminalExited>();
            *closing = Some(ClosingTerminal {
                timer: 0.0,
                duration: 0.25,
                entity,
            });
        }
    }

    if let Some(c) = closing.as_mut() {
        c.timer += time.delta_secs();
        let t = (c.timer / c.duration).clamp(0.0, 1.0);

        // Ease-out quad: fast shrink.
        let scale = 1.0 - t * t;

        if let Ok(mut transform) = transform_query.get_mut(c.entity) {
            transform.scale = Vec3::splat(scale);
        }

        if t >= 1.0 {
            commands.entity(c.entity).despawn();
            *closing = None;
            // Respawn a new terminal.
            spawn_terminal(&mut spawn_writer);
        }
    }
}

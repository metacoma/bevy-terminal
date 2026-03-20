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
        .add_systems(Update, (auto_focus_terminal, handle_terminal_close, animate_spawn))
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

/// Marker component for the scale-in animation on spawn.
#[derive(Component)]
struct SpawnAnimation {
    timer: f32,
    duration: f32,
}

/// Animate newly spawned terminals scaling in from 0 to 1.
fn animate_spawn(
    mut query: Query<(Entity, &mut Transform, &mut SpawnAnimation)>,
    new_terminals: Query<Entity, Added<Terminal>>,
    time: Res<Time>,
    mut commands: Commands,
) {
    // Tag new terminals with the spawn animation.
    for entity in new_terminals.iter() {
        commands.entity(entity).insert(SpawnAnimation {
            timer: 0.0,
            duration: 0.1,
        });
    }

    for (entity, mut transform, mut anim) in query.iter_mut() {
        anim.timer += time.delta_secs();
        let t = (anim.timer / anim.duration).clamp(0.0, 1.0);

        // Ease-out quad: snappy scale-in.
        let scale = t * (2.0 - t); // equivalent to 1 - (1-t)^2

        transform.scale = Vec3::splat(scale);

        if t >= 1.0 {
            transform.scale = Vec3::ONE;
            commands.entity(entity).remove::<SpawnAnimation>();
        }
    }
}

enum CloseState {
    Animating { timer: f32, duration: f32, entity: Entity },
    /// Entity despawned, spawn new terminal next frame.
    WaitingToRespawn,
}

/// Shrink-animate a closing terminal (0.2s), then respawn a fresh one.
fn handle_terminal_close(
    exited_query: Query<Entity, (With<Terminal>, With<TerminalExited>)>,
    mut state: Local<Option<CloseState>>,
    mut transform_query: Query<&mut Transform>,
    time: Res<Time>,
    mut commands: Commands,
    mut spawn_writer: MessageWriter<SpawnTerminal>,
) {
    match state.as_mut() {
        None => {
            if let Some(entity) = exited_query.iter().next() {
                *state = Some(CloseState::Animating {
                    timer: 0.0,
                    duration: 0.2,
                    entity,
                });
            }
        }
        Some(CloseState::Animating { timer, duration, entity }) => {
            *timer += time.delta_secs();
            let t = (*timer / *duration).clamp(0.0, 1.0);

            let scale = (1.0 - t) * (1.0 - t);

            if let Ok(mut transform) = transform_query.get_mut(*entity) {
                transform.scale = Vec3::splat(scale);
            }

            if t >= 1.0 {
                commands.entity(*entity).despawn();
                *state = Some(CloseState::WaitingToRespawn);
            }
        }
        Some(CloseState::WaitingToRespawn) => {
            spawn_terminal(&mut spawn_writer);
            *state = None;
        }
    }
}

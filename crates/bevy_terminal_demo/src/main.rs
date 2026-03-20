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

/// Tracks the spawn slide-in animation.
#[derive(Component)]
struct SpawnAnimation {
    timer: f32,
    duration: f32,
    base_y: f32,
}

const SPAWN_SLIDE_OFFSET: f32 = 15.0;
const SPAWN_SCALE_START: f32 = 0.8;

/// Animate newly spawned terminals: scale 0.8→1, slide down, ease-out cubic.
fn animate_spawn(
    mut query: Query<(Entity, &mut Transform, &mut SpawnAnimation)>,
    new_terminals: Query<Entity, Added<Terminal>>,
    time: Res<Time>,
    mut commands: Commands,
) {
    for entity in new_terminals.iter() {
        commands.entity(entity).insert(SpawnAnimation {
            timer: 0.0,
            duration: 0.15,
            base_y: 0.0, // will be set on first animation tick
        });
    }

    for (entity, mut transform, mut anim) in query.iter_mut() {
        if anim.timer == 0.0 {
            anim.base_y = transform.translation.y;
        }
        anim.timer += time.delta_secs();
        let t = (anim.timer / anim.duration).clamp(0.0, 1.0);

        // Ease-out cubic: smooth deceleration.
        let ease = 1.0 - (1.0 - t).powi(3);

        let scale = SPAWN_SCALE_START + (1.0 - SPAWN_SCALE_START) * ease;
        transform.scale = Vec3::splat(scale);

        // Slide down from above.
        transform.translation.y = anim.base_y + SPAWN_SLIDE_OFFSET * (1.0 - ease);

        if t >= 1.0 {
            transform.scale = Vec3::ONE;
            transform.translation.y = anim.base_y;
            commands.entity(entity).remove::<SpawnAnimation>();
        }
    }
}

enum CloseState {
    Animating { timer: f32, duration: f32, entity: Entity, base_y: f32 },
    /// Entity despawned, spawn new terminal next frame.
    WaitingToRespawn,
}

/// Shrink-animate a closing terminal, then respawn a fresh one.
fn handle_terminal_close(
    mut transforms: Query<&mut Transform>,
    exited_query: Query<Entity, (With<Terminal>, With<TerminalExited>)>,
    mut state: Local<Option<CloseState>>,
    time: Res<Time>,
    mut commands: Commands,
    mut spawn_writer: MessageWriter<SpawnTerminal>,
) {
    match state.as_mut() {
        None => {
            if let Some(entity) = exited_query.iter().next() {
                let base_y = transforms
                    .get(entity)
                    .map(|t| t.translation.y)
                    .unwrap_or(0.0);
                *state = Some(CloseState::Animating {
                    timer: 0.0,
                    duration: 0.15,
                    entity,
                    base_y,
                });
            }
        }
        Some(CloseState::Animating { timer, duration, entity, base_y }) => {
            *timer += time.delta_secs();
            let t = (*timer / *duration).clamp(0.0, 1.0);

            // Ease-in cubic: accelerates out.
            let ease = t * t * t;

            let scale = 1.0 - (1.0 - SPAWN_SCALE_START) * ease;

            if let Ok(mut transform) = transforms.get_mut(*entity) {
                transform.scale = Vec3::splat(scale);
                transform.translation.y = *base_y - SPAWN_SLIDE_OFFSET * ease;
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

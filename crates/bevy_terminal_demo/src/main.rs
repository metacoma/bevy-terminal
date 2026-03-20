use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use bevy_terminal::{
    BevyTerminalPlugin, SpawnTerminal, Terminal, TerminalConfig, TerminalExited, TerminalFocused,
};

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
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
                }),
        )
        .add_plugins(BevyTerminalPlugin)
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (auto_focus_terminal, handle_terminal_close, animate_spawn),
        )
        .run();
}

const GRID_COLS: u32 = 80;
const GRID_ROWS: u32 = 24;
const CELL_WIDTH: f32 = 8.4;
const CELL_HEIGHT: f32 = 16.8;
const GAP: f32 = 16.0;

fn setup(mut commands: Commands, mut spawn_writer: MessageWriter<SpawnTerminal>) {
    commands.spawn(Camera2d);

    let term_w = GRID_COLS as f32 * CELL_WIDTH;
    let term_h = GRID_ROWS as f32 * CELL_HEIGHT;

    let total_w = term_w * 2.0 + GAP;
    let total_h = term_h * 2.0 + GAP;

    for row in 0..2 {
        for col in 0..2 {
            let x = -total_w * 0.5 + term_w * 0.5 + col as f32 * (term_w + GAP);
            let y = total_h * 0.5 - term_h * 0.5 - row as f32 * (term_h + GAP);

            spawn_writer.write(SpawnTerminal {
                config: TerminalConfig {
                    cols: GRID_COLS,
                    rows: GRID_ROWS,
                    ..default()
                },
                position: Vec3::new(x, y, 0.0),
            });
        }
    }
}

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

#[derive(Component)]
struct SpawnAnimation {
    timer: f32,
    duration: f32,
    base_y: f32,
}

const SPAWN_SLIDE_OFFSET: f32 = 15.0;
const SPAWN_SCALE_START: f32 = 0.8;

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
            base_y: 0.0,
        });
    }

    for (entity, mut transform, mut anim) in query.iter_mut() {
        if anim.timer == 0.0 {
            anim.base_y = transform.translation.y;
        }
        anim.timer += time.delta_secs();
        let t = (anim.timer / anim.duration).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t).powi(3);

        let scale = SPAWN_SCALE_START + (1.0 - SPAWN_SCALE_START) * ease;
        transform.scale = Vec3::splat(scale);
        transform.translation.y = anim.base_y + SPAWN_SLIDE_OFFSET * (1.0 - ease);

        if t >= 1.0 {
            transform.scale = Vec3::ONE;
            transform.translation.y = anim.base_y;
            commands.entity(entity).remove::<SpawnAnimation>();
        }
    }
}

enum CloseState {
    Animating {
        timer: f32,
        duration: f32,
        entity: Entity,
        base_y: f32,
    },
    WaitingToRespawn { position: Vec3 },
}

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
        Some(CloseState::Animating {
            timer,
            duration,
            entity,
            base_y,
        }) => {
            *timer += time.delta_secs();
            let t = (*timer / *duration).clamp(0.0, 1.0);
            let ease = t * t * t;

            let scale = 1.0 - (1.0 - SPAWN_SCALE_START) * ease;

            let position = if let Ok(mut transform) = transforms.get_mut(*entity) {
                transform.scale = Vec3::splat(scale);
                transform.translation.y = *base_y - SPAWN_SLIDE_OFFSET * ease;
                transform.translation
            } else {
                Vec3::ZERO
            };

            if t >= 1.0 {
                commands.entity(*entity).despawn();
                *state = Some(CloseState::WaitingToRespawn { position: Vec3::new(position.x, *base_y, position.z) });
            }
        }
        Some(CloseState::WaitingToRespawn { position }) => {
            let pos = *position;
            spawn_writer.write(SpawnTerminal {
                config: TerminalConfig {
                    cols: GRID_COLS,
                    rows: GRID_ROWS,
                    ..default()
                },
                position: pos,
            });
            *state = None;
        }
    }
}

mod mode_2d;
mod mode_3d;

use bevy::asset::AssetPlugin;
use bevy::pbr::MeshMaterial3d;
use bevy::prelude::*;
use bevy::sprite_render::MeshMaterial2d;
use bevy_terminal::{
    BevyTerminalPlugin, SpawnTerminal, Terminal, Terminal3d, TerminalConfig, TerminalDimensions,
    TerminalExited, TerminalFocused,
};
use bevy_terminal::render::material::TerminalMaterial;
use bevy_terminal::render::material3d::TerminalMaterial3d;
use bevy_terminal::render::systems::TerminalSsboHandle;
use mode_2d::{CameraController2d, Mode2dCameraPlugin};
use mode_3d::{Mode3dCameraPlugin, ModeEntity};

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum DemoMode {
    #[default]
    Mode2D,
    Mode3D,
}

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "bevy-terminal demo [2D] — F1 to toggle".into(),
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
        .add_plugins((Mode2dCameraPlugin, Mode3dCameraPlugin))
        .init_state::<DemoMode>()
        .add_systems(Startup, (setup, setup_status_bar))
        .add_systems(OnEnter(DemoMode::Mode2D), enter_2d_mode)
        .add_systems(OnEnter(DemoMode::Mode3D), enter_3d_mode)
        .add_systems(OnExit(DemoMode::Mode2D), cleanup_mode)
        .add_systems(OnExit(DemoMode::Mode3D), cleanup_mode)
        .add_systems(
            Update,
            (
                toggle_mode_system,
                close_button_2d_system,
                auto_focus_terminal,
                handle_terminal_close,
                animate_spawn,
                update_status_bar,
            ),
        )
        .run();
}

const GRID_COLS: u32 = 80;
const GRID_ROWS: u32 = 24;
const CELL_WIDTH: f32 = 8.4;
const CELL_HEIGHT: f32 = 16.8;
const GAP: f32 = 16.0;

fn setup(mut spawn_writer: MessageWriter<SpawnTerminal>) {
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

// ---------------------------------------------------------------------------
// Mode toggle
// ---------------------------------------------------------------------------

fn toggle_mode_system(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<DemoMode>>,
    mut next_state: ResMut<NextState<DemoMode>>,
) {
    if keys.just_pressed(KeyCode::F1) {
        match state.get() {
            DemoMode::Mode2D => next_state.set(DemoMode::Mode3D),
            DemoMode::Mode3D => next_state.set(DemoMode::Mode2D),
        }
    }
}

/// Cleanup shared between mode exits: despawn mode entities, strip rendering components.
fn cleanup_mode(
    mode_entities: Query<Entity, With<ModeEntity>>,
    terminals: Query<(Entity, Option<&bevy_terminal::TerminalBorder>), With<Terminal>>,
    mut commands: Commands,
) {
    // Despawn mode-specific entities (cameras, lights).
    for entity in mode_entities.iter() {
        commands.entity(entity).despawn();
    }

    // Strip all rendering components from terminals (both 2D and 3D).
    for (entity, border) in terminals.iter() {
        commands
            .entity(entity)
            .remove::<Mesh2d>()
            .remove::<MeshMaterial2d<TerminalMaterial>>()
            .remove::<Mesh3d>()
            .remove::<MeshMaterial3d<TerminalMaterial3d>>()
            .remove::<Terminal3d>()
            .remove::<TerminalSsboHandle>()
            .remove::<bevy_terminal::TerminalBorder>();

        // Despawn the border sprite entity if it exists.
        if let Some(border) = border {
            commands.entity(border.0).despawn();
        }
    }
}

fn enter_2d_mode(mut commands: Commands, mut windows: Query<&mut Window>) {
    commands.spawn((Camera2d, CameraController2d::default(), ModeEntity));

    if let Ok(mut window) = windows.single_mut() {
        window.title = "bevy-terminal demo [2D] — F1 to toggle".into();
    }
}

fn enter_3d_mode(
    mut commands: Commands,
    terminals: Query<Entity, With<Terminal>>,
    mut windows: Query<&mut Window>,
) {
    // Spawn camera and lights.
    mode_3d::spawn_3d_camera_and_lights(commands.reborrow());

    // Mark all existing terminals for 3D rendering.
    for entity in terminals.iter() {
        commands.entity(entity).insert(Terminal3d);
    }

    if let Ok(mut window) = windows.single_mut() {
        window.title = "bevy-terminal demo [3D] — F1 to toggle".into();
    }
}

// ---------------------------------------------------------------------------
// Shared demo systems
// ---------------------------------------------------------------------------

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

/// Marker: terminal was closed via close button (not shell exit). Prevents respawn.
#[derive(Component)]
pub(crate) struct ManualClose;

/// Marker: terminal is playing its close animation. When the animation finishes,
/// `TerminalExited` is (re-)inserted so the library's cleanup system can despawn it.
#[derive(Component)]
pub(crate) struct TerminalClosing;

#[derive(Component)]
struct SpawnAnimation {
    timer: f32,
    duration: f32,
    base_y: f32,
}

const SPAWN_SLIDE_OFFSET: f32 = 15.0;
const SPAWN_SCALE_START: f32 = 0.8;
const CLOSE_BUTTON_SIZE: f32 = 14.0;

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

/// Detect left-clicks in the top-right corner of 2D terminals to close them.
#[allow(clippy::type_complexity)]
fn close_button_2d_system(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    terminals: Query<
        (Entity, &Transform, &TerminalDimensions),
        (With<Terminal>, Without<Terminal3d>, Without<TerminalExited>, Without<TerminalClosing>),
    >,
    mut commands: Commands,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }

    let Ok(window) = windows.single() else { return };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };
    let Ok((camera, camera_gt)) = cameras.single() else {
        return;
    };
    let Ok(world_pos) = camera.viewport_to_world_2d(camera_gt, cursor_pos) else {
        return;
    };

    for (entity, transform, dims) in terminals.iter() {
        let half_w = dims.cols as f32 * dims.cell_width * 0.5;
        let half_h = dims.rows as f32 * dims.cell_height * 0.5;
        let pos = transform.translation.truncate();

        // Close button region: top-right corner of the terminal.
        let btn_right = pos.x + half_w;
        let btn_top = pos.y + half_h;
        let btn_left = btn_right - CLOSE_BUTTON_SIZE;
        let btn_bottom = btn_top - CLOSE_BUTTON_SIZE;

        if world_pos.x >= btn_left
            && world_pos.x <= btn_right
            && world_pos.y >= btn_bottom
            && world_pos.y <= btn_top
        {
            commands
                .entity(entity)
                .insert((TerminalClosing, ManualClose));
            return;
        }
    }
}

/// Handle close animations for all terminals with `TerminalClosing`.
///
/// Shell-exit terminals: `TerminalExited` is removed at animation start (preventing
/// the library's cleanup system from despawning mid-animation) and re-added when
/// the animation completes.  A replacement terminal is then spawned.
///
/// Close-button terminals (with `ManualClose`): only `TerminalClosing` is present
/// at animation start.  `TerminalExited` is inserted when the animation completes
/// to trigger library cleanup (no respawn).
#[allow(clippy::type_complexity)]
fn handle_terminal_close(
    mut transforms: Query<&mut Transform>,
    // Shell-exit: library added TerminalExited, we need to intercept before cleanup.
    newly_exited: Query<
        Entity,
        (
            With<Terminal>,
            With<TerminalExited>,
            Without<ManualClose>,
            Without<TerminalClosing>,
        ),
    >,
    // All terminals currently playing their close animation.
    closing_query: Query<
        (Entity, Has<ManualClose>),
        (With<Terminal>, With<TerminalClosing>),
    >,
    mut anim_timers: Local<Vec<(Entity, f32, f32, f32, bool)>>, // (entity, timer, duration, base_y, is_manual)
    time: Res<Time>,
    mut commands: Commands,
    mut spawn_writer: MessageWriter<SpawnTerminal>,
) {
    // 1. Intercept newly exited shell terminals: remove TerminalExited, add TerminalClosing.
    for entity in newly_exited.iter() {
        commands
            .entity(entity)
            .remove::<TerminalExited>()
            .insert(TerminalClosing);
    }

    // 2. Pick up any TerminalClosing entities that don't have an anim timer yet.
    for (entity, is_manual) in closing_query.iter() {
        if anim_timers.iter().any(|(e, ..)| *e == entity) {
            continue; // already tracked
        }
        let base_y = transforms
            .get(entity)
            .map(|t| t.translation.y)
            .unwrap_or(0.0);
        anim_timers.push((entity, 0.0, 0.15, base_y, is_manual));
    }

    // 3. Tick animations.
    let dt = time.delta_secs();
    let mut finished = Vec::new();

    for (entity, timer, duration, base_y, is_manual) in anim_timers.iter_mut() {
        *timer += dt;
        let t = (*timer / *duration).clamp(0.0, 1.0);
        let ease = t * t * t;

        let scale = 1.0 - (1.0 - SPAWN_SCALE_START) * ease;

        let position = if let Ok(mut transform) = transforms.get_mut(*entity) {
            transform.scale = Vec3::splat(scale);
            transform.translation.y = *base_y - SPAWN_SLIDE_OFFSET * ease;
            transform.translation
        } else {
            // Entity was despawned externally; clean up.
            finished.push(*entity);
            continue;
        };

        if t >= 1.0 {
            // Animation done — re-add TerminalExited so the library cleans up the PTY.
            commands
                .entity(*entity)
                .remove::<TerminalClosing>()
                .insert(TerminalExited { status: None });

            if !*is_manual {
                // Shell-exit: respawn a replacement terminal at the original position.
                spawn_writer.write(SpawnTerminal {
                    config: TerminalConfig {
                        cols: GRID_COLS,
                        rows: GRID_ROWS,
                        ..default()
                    },
                    position: Vec3::new(position.x, *base_y, position.z),
                });
            }

            finished.push(*entity);
        }
    }

    // 4. Remove finished entries.
    anim_timers.retain(|(e, ..)| !finished.contains(e));
}

// ---------------------------------------------------------------------------
// Status bar overlay
// ---------------------------------------------------------------------------

#[derive(Component)]
struct StatusBar;

fn setup_status_bar(mut commands: Commands) {
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: 13.0,
            ..default()
        },
        TextColor(Color::srgba(0.6, 0.65, 0.7, 0.9)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(8.0),
            left: Val::Px(12.0),
            ..default()
        },
        StatusBar,
    ));
}

fn update_status_bar(
    terminals: Query<Entity, With<Terminal>>,
    focused: Query<(), With<TerminalFocused>>,
    state: Res<State<DemoMode>>,
    mut status: Query<&mut Text, With<StatusBar>>,
) {
    let count = terminals.iter().count();
    let mode = match state.get() {
        DemoMode::Mode2D => "2D",
        DemoMode::Mode3D => "3D",
    };
    let focus_str = if focused.is_empty() {
        "none"
    } else {
        "active"
    };

    for mut text in status.iter_mut() {
        **text = format!(
            "Terminals: {}  |  Focus: {}  |  Mode: {}  |  F1 toggle  |  Ctrl+Tab cycle  |  Ctrl+N new",
            count, focus_str, mode
        );
    }
}

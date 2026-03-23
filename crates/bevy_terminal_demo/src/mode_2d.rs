use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy_terminal::{SpawnTerminal, Terminal, Terminal3d, TerminalConfig, TerminalDimensions, TerminalFocused};

/// Border padding used for hit detection (matches the library's border sprite size).
const BORDER_PADDING: f32 = 4.0;
/// Extra tolerance beyond the visible border for easier click targeting.
const DRAG_HIT_EXTRA: f32 = 8.0;
/// Total margin from content edge for drag hit detection.
const DRAG_HIT_MARGIN: f32 = BORDER_PADDING + DRAG_HIT_EXTRA;

/// Plugin that adds 2D camera controls and terminal positioning to the demo.
pub struct Mode2dCameraPlugin;

impl Plugin for Mode2dCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TerminalZOrder>().add_systems(
            Update,
            (
                camera_pan_system,
                camera_zoom_system,
                camera_interpolation_system,
                terminal_drag_system,
                ctrl_n_spawn_system,
                bring_focused_to_front,
            )
                .chain(),
        );
    }
}

/// Attach to a `Camera2d` entity to enable pan-and-zoom controls.
///
/// Pan: middle-mouse-drag or Ctrl+left-drag.
/// Zoom: mouse scroll wheel (logarithmic scaling, zoom toward cursor).
#[derive(Component)]
pub struct CameraController2d {
    pub target_position: Vec2,
    pub target_scale: f32,
    pub min_scale: f32,
    pub max_scale: f32,
    pub zoom_sensitivity: f32,
    /// Interpolation speed (higher = snappier).
    pub smoothing: f32,
    /// Tracks cursor for computing drag deltas.
    last_cursor_pos: Option<Vec2>,
}

impl Default for CameraController2d {
    fn default() -> Self {
        Self {
            target_position: Vec2::ZERO,
            target_scale: 1.0,
            min_scale: 0.1,
            max_scale: 10.0,
            zoom_sensitivity: 0.15,
            smoothing: 20.0,
            last_cursor_pos: None,
        }
    }
}

fn is_pan_input(mouse: &ButtonInput<MouseButton>, keys: &ButtonInput<KeyCode>) -> bool {
    mouse.pressed(MouseButton::Middle)
        || (mouse.pressed(MouseButton::Left)
            && (keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight)))
}

/// Extract the orthographic scale from a Projection component, defaulting to 1.0.
fn ortho_scale(projection: &Projection) -> f32 {
    match projection {
        Projection::Orthographic(ortho) => ortho.scale,
        _ => 1.0,
    }
}

fn camera_pan_system(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window>,
    mut query: Query<(&mut CameraController2d, &Projection)>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let panning = is_pan_input(&mouse, &keys);

    for (mut ctrl, projection) in query.iter_mut() {
        if panning {
            if let Some(cursor_pos) = window.cursor_position() {
                if let Some(last) = ctrl.last_cursor_pos {
                    let delta = cursor_pos - last;
                    let scale = ortho_scale(projection);
                    // Screen to world: flip Y, scale by projection scale.
                    // Negative X so dragging right moves the view right (camera left).
                    ctrl.target_position += Vec2::new(-delta.x, delta.y) * scale;
                }
                ctrl.last_cursor_pos = Some(cursor_pos);
            }
        } else {
            ctrl.last_cursor_pos = None;
        }
    }
}

fn camera_zoom_system(
    mut scroll_events: MessageReader<MouseWheel>,
    windows: Query<&Window>,
    mut query: Query<&mut CameraController2d>,
) {
    let scroll: f32 = scroll_events.read().map(|e| e.y).sum();
    if scroll == 0.0 {
        return;
    }

    let Ok(window) = windows.single() else {
        return;
    };
    let cursor_screen = window.cursor_position();
    let window_size = Vec2::new(window.width(), window.height());

    for mut ctrl in query.iter_mut() {
        let old_scale = ctrl.target_scale;
        // Logarithmic zoom: exponential factor per scroll unit for intuitive feel.
        let factor = (-scroll * ctrl.zoom_sensitivity).exp();
        let new_scale = (old_scale * factor).clamp(ctrl.min_scale, ctrl.max_scale);
        ctrl.target_scale = new_scale;

        // Zoom toward cursor: adjust position so the world point under the cursor stays fixed.
        if let Some(cursor_pos) = cursor_screen {
            let offset_from_center = cursor_pos - window_size / 2.0;
            // Convert screen offset to world offset (flip Y for screen->world).
            let world_offset = Vec2::new(offset_from_center.x, -offset_from_center.y);
            ctrl.target_position += world_offset * (old_scale - new_scale);
        }
    }
}

fn camera_interpolation_system(
    time: Res<Time>,
    mut query: Query<(&CameraController2d, &mut Transform, &mut Projection)>,
) {
    let dt = time.delta_secs();
    for (ctrl, mut transform, mut projection) in query.iter_mut() {
        // Frame-rate independent exponential smoothing.
        let t = 1.0 - (-ctrl.smoothing * dt).exp();

        let pos = transform.translation.xy().lerp(ctrl.target_position, t);
        transform.translation.x = pos.x;
        transform.translation.y = pos.y;

        if let Projection::Orthographic(ref mut ortho) = *projection {
            ortho.scale += (ctrl.target_scale - ortho.scale) * t;
        }
    }
}

// ---------------------------------------------------------------------------
// Terminal drag-to-reposition
// ---------------------------------------------------------------------------

struct DragState {
    entity: Entity,
    /// Offset from terminal center to the grab point in world space.
    offset: Vec2,
}

fn terminal_drag_system(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    terminals: Query<(Entity, &TerminalDimensions), With<Terminal>>,
    mut transforms: Query<&mut Transform>,
    mut drag_state: Local<Option<DragState>>,
    focused: Query<Entity, With<TerminalFocused>>,
    mut commands: Commands,
) {
    // Ctrl+left is camera pan, not terminal drag.
    let ctrl_held = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);

    // On release, end drag.
    if mouse.just_released(MouseButton::Left) {
        *drag_state = None;
        return;
    }

    let Ok(window) = windows.single() else {
        return;
    };
    let Ok((camera, camera_gt)) = cameras.single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };
    let Ok(world_pos) = camera.viewport_to_world_2d(camera_gt, cursor_pos) else {
        return;
    };

    if mouse.just_pressed(MouseButton::Left) && !ctrl_held {
        // Find the topmost terminal whose border area contains the click,
        // but whose content area does NOT (border ring only).
        let mut best: Option<(Entity, f32)> = None; // (entity, z)

        for (entity, dims) in terminals.iter() {
            let Ok(transform) = transforms.get(entity) else {
                continue;
            };
            let pos = transform.translation.truncate();
            let z = transform.translation.z;
            let half_content = Vec2::new(
                dims.cols as f32 * dims.cell_width * 0.5,
                dims.rows as f32 * dims.cell_height * 0.5,
            );
            let half_border = half_content + Vec2::splat(DRAG_HIT_MARGIN);

            let in_border = world_pos.x >= pos.x - half_border.x
                && world_pos.x <= pos.x + half_border.x
                && world_pos.y >= pos.y - half_border.y
                && world_pos.y <= pos.y + half_border.y;
            let in_content = world_pos.x > pos.x - half_content.x
                && world_pos.x < pos.x + half_content.x
                && world_pos.y > pos.y - half_content.y
                && world_pos.y < pos.y + half_content.y;

            if in_border && !in_content {
                if best.map_or(true, |(_, best_z)| z > best_z) {
                    best = Some((entity, z));
                }
            }
        }

        if let Some((entity, _)) = best {
            let Ok(transform) = transforms.get(entity) else {
                return;
            };
            let offset = transform.translation.truncate() - world_pos;
            *drag_state = Some(DragState { entity, offset });

            // Focus the dragged terminal.
            for focused_entity in focused.iter() {
                if focused_entity != entity {
                    commands.entity(focused_entity).remove::<TerminalFocused>();
                }
            }
            commands.entity(entity).insert(TerminalFocused);
        }
    }

    // Continue dragging.
    if mouse.pressed(MouseButton::Left) {
        if let Some(ref state) = *drag_state {
            if let Ok(mut transform) = transforms.get_mut(state.entity) {
                let new_pos = world_pos + state.offset;
                transform.translation.x = new_pos.x;
                transform.translation.y = new_pos.y;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Z-ordering: bring focused terminal to front
// ---------------------------------------------------------------------------

#[derive(Resource, Default)]
struct TerminalZOrder {
    next_z: f32,
}

fn bring_focused_to_front(
    focused: Query<Entity, Added<TerminalFocused>>,
    mut transforms: Query<&mut Transform, (With<Terminal>, Without<Terminal3d>)>,
    mut z_order: ResMut<TerminalZOrder>,
) {
    for entity in focused.iter() {
        z_order.next_z += 1.0;
        if let Ok(mut transform) = transforms.get_mut(entity) {
            transform.translation.z = z_order.next_z;
        }
    }
}

// ---------------------------------------------------------------------------
// Ctrl+N: spawn new terminal at camera center
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn ctrl_n_spawn_system(
    keys: Res<ButtonInput<KeyCode>>,
    mut spawn_writer: MessageWriter<SpawnTerminal>,
    cameras: Query<&Transform, With<CameraController2d>>,
    mut spawn_count: Local<u32>,
    mut pending_focus: Local<bool>,
    new_terminals: Query<Entity, Added<Terminal>>,
    focused: Query<Entity, With<TerminalFocused>>,
    mut commands: Commands,
) {
    // Focus the newest terminal if we're waiting for a Ctrl+N spawn to appear.
    if *pending_focus && !new_terminals.is_empty() {
        *pending_focus = false;
        if let Some(new_entity) = new_terminals.iter().last() {
            for entity in focused.iter() {
                if entity != new_entity {
                    commands.entity(entity).remove::<TerminalFocused>();
                }
            }
            commands.entity(new_entity).insert(TerminalFocused);
        }
    }

    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    if !ctrl || !keys.just_pressed(KeyCode::KeyN) {
        return;
    }

    let camera_pos = cameras
        .iter()
        .next()
        .map(|t| t.translation.truncate())
        .unwrap_or_default();

    // Cascade offset so sequential spawns don't stack exactly.
    *spawn_count += 1;
    let cascade = (*spawn_count % 5) as f32;
    let offset = Vec2::new(20.0 * cascade, -20.0 * cascade);

    spawn_writer.write(SpawnTerminal {
        config: TerminalConfig {
            cols: 80,
            rows: 24,
            ..default()
        },
        position: Vec3::new(camera_pos.x + offset.x, camera_pos.y + offset.y, 0.0),
    });
    *pending_focus = true;
}

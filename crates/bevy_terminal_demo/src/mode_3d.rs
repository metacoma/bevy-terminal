use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy_terminal::{Terminal, Terminal3d, TerminalDimensions, TerminalExited, TerminalFocused};

use super::{ManualClose, TerminalClosing, CLOSE_BUTTON_SIZE};

/// Plugin that adds 3D orbit camera controls and scene lighting.
pub struct Mode3dCameraPlugin;

impl Plugin for Mode3dCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                mark_terminals_3d,
                orbit_rotate_system,
                orbit_zoom_system,
                orbit_pan_system,
                orbit_interpolation_system,
                click_focus_3d_system,
            )
                .chain(),
        );
    }
}

/// Attach to a `Camera3d` entity for orbit controls.
///
/// Orbit: right-click drag to rotate around target.
/// Zoom: scroll wheel to change distance.
/// Pan: middle-click drag to translate the orbit target.
#[derive(Component)]
pub struct OrbitController {
    /// Point the camera orbits around.
    pub target: Vec3,
    /// Horizontal angle in radians.
    pub yaw: f32,
    /// Vertical angle in radians (clamped to avoid gimbal lock).
    pub pitch: f32,
    /// Distance from target.
    pub distance: f32,
    pub min_distance: f32,
    pub max_distance: f32,
    pub rotate_sensitivity: f32,
    pub zoom_sensitivity: f32,
    pub pan_sensitivity: f32,
    pub smoothing: f32,
    // Interpolation targets
    target_yaw: f32,
    target_pitch: f32,
    target_distance: f32,
    target_target: Vec3,
    // Drag tracking
    last_cursor_pos: Option<Vec2>,
    last_middle_pos: Option<Vec2>,
}

impl Default for OrbitController {
    fn default() -> Self {
        let yaw = std::f32::consts::FRAC_PI_4;
        let pitch = 0.4;
        let distance = 800.0;
        Self {
            target: Vec3::ZERO,
            yaw,
            pitch,
            distance,
            min_distance: 50.0,
            max_distance: 5000.0,
            rotate_sensitivity: 0.005,
            zoom_sensitivity: 0.15,
            pan_sensitivity: 1.0,
            smoothing: 15.0,
            target_yaw: yaw,
            target_pitch: pitch,
            target_distance: distance,
            target_target: Vec3::ZERO,
            last_cursor_pos: None,
            last_middle_pos: None,
        }
    }
}

impl OrbitController {
    /// Compute camera position from spherical coordinates.
    fn camera_position(&self) -> Vec3 {
        let x = self.distance * self.pitch.cos() * self.yaw.cos();
        let z = self.distance * self.pitch.cos() * self.yaw.sin();
        let y = self.distance * self.pitch.sin();
        self.target + Vec3::new(x, y, z)
    }
}

fn orbit_rotate_system(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    mut query: Query<&mut OrbitController>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let rotating = mouse.pressed(MouseButton::Right);

    for mut ctrl in query.iter_mut() {
        if rotating {
            if let Some(cursor_pos) = window.cursor_position() {
                if let Some(last) = ctrl.last_cursor_pos {
                    let delta = cursor_pos - last;
                    ctrl.target_yaw -= delta.x * ctrl.rotate_sensitivity;
                    ctrl.target_pitch -= delta.y * ctrl.rotate_sensitivity;
                    // Clamp pitch to avoid flipping (just under 90 degrees).
                    ctrl.target_pitch = ctrl
                        .target_pitch
                        .clamp(-std::f32::consts::FRAC_PI_2 + 0.05, std::f32::consts::FRAC_PI_2 - 0.05);
                }
                ctrl.last_cursor_pos = Some(cursor_pos);
            }
        } else {
            ctrl.last_cursor_pos = None;
        }
    }
}

fn orbit_zoom_system(
    mut scroll_events: MessageReader<MouseWheel>,
    mut query: Query<&mut OrbitController>,
) {
    let scroll: f32 = scroll_events.read().map(|e| e.y).sum();
    if scroll == 0.0 {
        return;
    }

    for mut ctrl in query.iter_mut() {
        // Logarithmic zoom.
        let factor = (-scroll * ctrl.zoom_sensitivity).exp();
        ctrl.target_distance =
            (ctrl.target_distance * factor).clamp(ctrl.min_distance, ctrl.max_distance);
    }
}

fn orbit_pan_system(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    mut query: Query<(&mut OrbitController, &Transform)>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let panning = mouse.pressed(MouseButton::Middle);

    for (mut ctrl, transform) in query.iter_mut() {
        if panning {
            if let Some(cursor_pos) = window.cursor_position() {
                if let Some(last) = ctrl.last_middle_pos {
                    let delta = cursor_pos - last;
                    // Pan in the camera's local right/up plane.
                    let right = transform.right();
                    let up = transform.up();
                    let scale = ctrl.distance * ctrl.pan_sensitivity * 0.002;
                    ctrl.target_target -= right * delta.x * scale;
                    ctrl.target_target += up * delta.y * scale;
                }
                ctrl.last_middle_pos = Some(cursor_pos);
            }
        } else {
            ctrl.last_middle_pos = None;
        }
    }
}

fn orbit_interpolation_system(
    time: Res<Time>,
    mut query: Query<(&mut OrbitController, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (mut ctrl, mut transform) in query.iter_mut() {
        let t = 1.0 - (-ctrl.smoothing * dt).exp();

        ctrl.yaw += (ctrl.target_yaw - ctrl.yaw) * t;
        ctrl.pitch += (ctrl.target_pitch - ctrl.pitch) * t;
        ctrl.distance += (ctrl.target_distance - ctrl.distance) * t;
        ctrl.target = ctrl.target.lerp(ctrl.target_target, t);

        let pos = ctrl.camera_position();
        *transform = Transform::from_translation(pos).looking_at(ctrl.target, Vec3::Y);
    }
}

/// Marker for mode-specific entities (cameras, lights) that are despawned on mode switch.
#[derive(Component)]
pub struct ModeEntity;

/// Spawn the 3D camera with orbit controls and scene lighting.
/// Terminals are NOT spawned here - they are managed by the mode transition system.
pub fn spawn_3d_camera_and_lights(mut commands: Commands) {
    // Camera with ambient light for base terminal readability.
    commands.spawn((
        Camera3d::default(),
        OrbitController::default(),
        AmbientLight {
            color: Color::WHITE,
            brightness: 500.0,
            affects_lightmapped_meshes: true,
        },
        ModeEntity,
    ));

    // Directional light for depth cues.
    commands.spawn((
        DirectionalLight {
            illuminance: 2000.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.7, 0.3, 0.0)),
        ModeEntity,
    ));
}

// ---------------------------------------------------------------------------
// Mark new terminals as 3D and position them in the arc
// ---------------------------------------------------------------------------

/// Marks newly spawned Terminal entities with Terminal3d when in 3D mode.
/// Only runs when an OrbitController camera exists (i.e., 3D mode is active).
fn mark_terminals_3d(
    new_terminals: Query<Entity, (Added<Terminal>, Without<Terminal3d>)>,
    orbit_camera: Query<(), With<OrbitController>>,
    mut commands: Commands,
) {
    if orbit_camera.is_empty() {
        return;
    }
    for entity in new_terminals.iter() {
        commands.entity(entity).insert(Terminal3d);
    }
}

// ---------------------------------------------------------------------------
// 3D click-to-focus via raycast against terminal planes
// ---------------------------------------------------------------------------

fn click_focus_3d_system(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    terminals: Query<(Entity, &GlobalTransform, &TerminalDimensions), (With<Terminal>, With<Terminal3d>, Without<TerminalExited>, Without<TerminalClosing>)>,
    focused: Query<Entity, With<TerminalFocused>>,
    mut commands: Commands,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }

    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };
    let Ok((camera, camera_gt)) = cameras.single() else {
        return;
    };
    let Some(ray) = camera.viewport_to_world(camera_gt, cursor_pos).ok() else {
        return;
    };

    // Test ray against each terminal plane and find the closest hit.
    let mut closest: Option<(Entity, f32, Vec3)> = None;

    for (entity, global_transform, dims) in terminals.iter() {
        let half_w = dims.cols as f32 * dims.cell_width * 0.5;
        let half_h = dims.rows as f32 * dims.cell_height * 0.5;

        // The terminal plane's normal in world space (local Z axis).
        let normal = global_transform.forward().as_vec3();
        let plane_origin = global_transform.translation();

        // Ray-plane intersection: t = dot(plane_origin - ray.origin, normal) / dot(ray.direction, normal)
        let denom = ray.direction.dot(normal);
        if denom.abs() < 1e-6 {
            continue; // Ray parallel to plane.
        }
        let t = (plane_origin - ray.origin).dot(normal) / denom;
        if t < 0.0 {
            continue; // Behind the camera.
        }

        // Hit point in world space.
        let hit = ray.origin + ray.direction * t;

        // Convert to local space to check bounds.
        let local = global_transform.affine().inverse().transform_point3(hit);
        if local.x.abs() <= half_w && local.y.abs() <= half_h {
            if closest.map_or(true, |(_, best_t, _)| t < best_t) {
                closest = Some((entity, t, local));
            }
        }
    }

    if let Some((entity, _, local_hit)) = closest {
        // Check if click is in the close button region (top-right corner in local space).
        // In local space, the terminal spans [-half_w, half_w] x [-half_h, half_h].
        // Top-right is (+half_w, +half_h).
        let dims = terminals.get(entity).unwrap().2;
        let half_w = dims.cols as f32 * dims.cell_width * 0.5;
        let half_h = dims.rows as f32 * dims.cell_height * 0.5;

        if local_hit.x >= half_w - CLOSE_BUTTON_SIZE && local_hit.y >= half_h - CLOSE_BUTTON_SIZE {
            commands
                .entity(entity)
                .insert((TerminalClosing, ManualClose));
            return;
        }

        for focused_entity in focused.iter() {
            if focused_entity != entity {
                commands.entity(focused_entity).remove::<TerminalFocused>();
            }
        }
        commands.entity(entity).insert(TerminalFocused);
    }
}

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::MouseWheel;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy_terminal::{
    Terminal, Terminal3d, TerminalConfig, TerminalDimensions, TerminalExited, TerminalFocused,
    TerminalTheme,
};

use super::TerminalClosing;
use crate::mode_3d::ModeEntity;

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

pub struct CommandDeckPlugin;

impl Plugin for CommandDeckPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                mark_terminals_3d_deck,
                deck_orbit_rotate,
                deck_orbit_zoom,
                deck_orbit_pan,
                deck_orbit_interpolation,
                deck_click_and_drag,
                animate_focused_glow,
                update_focus_ring,
                update_station_labels,
                animate_particles,
            )
                .chain(),
        );
    }
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const STATION_COUNT: usize = 5;
const ARC_RADIUS: f32 = 500.0;
const ARC_SPAN: f32 = std::f32::consts::PI * 0.7;
const TERMINAL_Y: f32 = 80.0;
const TERMINAL_TILT: f32 = 0.15;

const STATION_NAMES: [&str; STATION_COUNT] = ["NAV", "COMMS", "SYSTEMS", "LOGS", "HELM"];

const STATION_COLORS: [Color; STATION_COUNT] = [
    Color::srgb(0.2, 0.6, 1.0),  // NAV — blue
    Color::srgb(0.2, 1.0, 0.4),  // COMMS — green
    Color::srgb(1.0, 0.7, 0.2),  // SYSTEMS — amber
    Color::srgb(0.8, 0.3, 1.0),  // LOGS — purple
    Color::srgb(1.0, 0.3, 0.3),  // HELM — red
];

const GRID_SIZE: f32 = 1600.0;
const GRID_LINES: u32 = 20;
const PARTICLE_COUNT: usize = 80;

/// Sci-fi terminal theme: pure black background for clean 3D rendering.
fn sci_fi_theme() -> TerminalTheme {
    TerminalTheme {
        background: [0x00, 0x00, 0x00],
        foreground: [0xc0, 0xe0, 0xff],     // cool blue-white
        cursor_color: [0x00, 0xff, 0xcc],    // cyan-green
        selection_bg: [0x40, 0x80, 0xff, 0x44],
        ansi_colors: [
            [0x00, 0x00, 0x00], // 0  black
            [0xff, 0x55, 0x55], // 1  red
            [0x55, 0xff, 0x88], // 2  green
            [0xff, 0xdd, 0x55], // 3  yellow
            [0x55, 0x99, 0xff], // 4  blue
            [0xcc, 0x77, 0xff], // 5  magenta
            [0x55, 0xee, 0xdd], // 6  cyan
            [0xdd, 0xdd, 0xdd], // 7  white
            [0x88, 0x88, 0x88], // 8  bright black
            [0xff, 0x88, 0x88], // 9  bright red
            [0x88, 0xff, 0xaa], // 10 bright green
            [0xff, 0xee, 0x88], // 11 bright yellow
            [0x88, 0xbb, 0xff], // 12 bright blue
            [0xdd, 0x99, 0xff], // 13 bright magenta
            [0x88, 0xff, 0xee], // 14 bright cyan
            [0xff, 0xff, 0xff], // 15 bright white
        ],
    }
}

// ---------------------------------------------------------------------------
// Components
// ---------------------------------------------------------------------------

#[derive(Component)]
pub struct DeckOrbitController {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub min_distance: f32,
    pub max_distance: f32,
    pub rotate_sensitivity: f32,
    pub zoom_sensitivity: f32,
    pub pan_sensitivity: f32,
    pub smoothing: f32,
    target_yaw: f32,
    target_pitch: f32,
    target_distance: f32,
    target_target: Vec3,
    last_cursor_pos: Option<Vec2>,
    last_middle_pos: Option<Vec2>,
}

impl Default for DeckOrbitController {
    fn default() -> Self {
        let yaw = 0.0;
        let pitch = 0.35;
        let distance = 700.0;
        let target = Vec3::new(0.0, TERMINAL_Y * 0.5, 0.0);
        Self {
            target,
            yaw,
            pitch,
            distance,
            min_distance: 100.0,
            max_distance: 2500.0,
            rotate_sensitivity: 0.005,
            zoom_sensitivity: 0.15,
            pan_sensitivity: 1.0,
            smoothing: 12.0,
            target_yaw: yaw,
            target_pitch: pitch,
            target_distance: distance,
            target_target: target,
            last_cursor_pos: None,
            last_middle_pos: None,
        }
    }
}

impl DeckOrbitController {
    fn camera_position(&self) -> Vec3 {
        let x = self.distance * self.pitch.cos() * self.yaw.cos();
        let z = self.distance * self.pitch.cos() * self.yaw.sin();
        let y = self.distance * self.pitch.sin();
        self.target + Vec3::new(x, y, z)
    }
}

/// Links a station accent light to its index.
#[derive(Component)]
#[allow(dead_code)]
pub struct StationAccent {
    pub station_index: usize,
}

/// Grid floor entity.
#[derive(Component)]
pub struct GridFloor;

/// Floating particle.
#[derive(Component)]
pub struct DeckParticle {
    pub base_y: f32,
    pub phase: f32,
}

/// Focus ring mesh entity — tracks the focused terminal.
#[derive(Component)]
pub struct FocusRing;

/// Station label UI node.
#[derive(Component)]
pub struct StationLabel {
    pub world_pos: Vec3,
}

#[derive(Component)]
pub struct DeckOriented;

// ---------------------------------------------------------------------------
// Scene setup
// ---------------------------------------------------------------------------

pub fn spawn_command_deck(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut spawn_writer: MessageWriter<bevy_terminal::SpawnTerminal>,
) {
    // --- Camera ---
    commands.spawn((
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb(0.01, 0.01, 0.02)),
            ..default()
        },
        Tonemapping::TonyMcMapface,
        Bloom {
            intensity: 0.08,
            low_frequency_boost: 0.15,
            low_frequency_boost_curvature: 0.3,
            high_pass_frequency: 0.9,
            ..Bloom::NATURAL
        },
        AmbientLight {
            color: Color::srgb(0.3, 0.35, 0.5),
            brightness: 30.0,
            ..default()
        },
        DeckOrbitController::default(),
        ModeEntity,
    ));

    // --- Grid floor ---
    spawn_grid_floor(&mut commands, &mut meshes, &mut materials);

    // --- Focus ring mesh (initially hidden at origin) ---
    let ring_material = materials.add(StandardMaterial {
        emissive: LinearRgba::rgb(4.0, 8.0, 16.0),
        base_color: Color::BLACK,
        ..default()
    });
    // Thin ring made from a torus-like shape (scaled cuboid frame)
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 0.3).mesh())),
        MeshMaterial3d(ring_material),
        Transform::from_scale(Vec3::ZERO), // Hidden until a terminal is focused
        ModeEntity,
        FocusRing,
    ));

    // --- Terminals in arc ---
    let theme = sci_fi_theme();
    for i in 0..STATION_COUNT {
        let t = i as f32 / (STATION_COUNT - 1) as f32;
        let angle = -ARC_SPAN * 0.5 + ARC_SPAN * t;

        let x = ARC_RADIUS * angle.sin();
        let z = -ARC_RADIUS * angle.cos();
        let position = Vec3::new(x, TERMINAL_Y, z);

        spawn_writer.write(bevy_terminal::SpawnTerminal {
            config: TerminalConfig {
                cols: 80,
                rows: 24,
                theme: theme.clone(),
                ..default()
            },
            position,
        });

        // Station point light
        let color = STATION_COLORS[i];
        commands.spawn((
            PointLight {
                color,
                intensity: 8000.0,
                range: 300.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(position + Vec3::new(0.0, 50.0, 30.0)),
            ModeEntity,
            StationAccent { station_index: i },
        ));

        // Emissive station marker sphere
        let marker_color = STATION_COLORS[i].to_linear();
        let emissive = LinearRgba::rgb(
            marker_color.red * 50.0,
            marker_color.green * 50.0,
            marker_color.blue * 50.0,
        );
        commands.spawn((
            Mesh3d(meshes.add(Sphere::new(3.0).mesh().ico(2).unwrap())),
            MeshMaterial3d(materials.add(StandardMaterial {
                emissive,
                base_color: Color::BLACK,
                ..default()
            })),
            Transform::from_translation(Vec3::new(x, 5.0, z)),
            ModeEntity,
        ));

        // Station label (screen-space UI overlay)
        let label_color = STATION_COLORS[i];
        commands.spawn((
            Text::new(STATION_NAMES[i]),
            TextFont {
                font_size: 14.0.into(),
                ..default()
            },
            TextColor(label_color),
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            StationLabel {
                world_pos: position + Vec3::new(0.0, 110.0, 0.0),
            },
            ModeEntity,
        ));
    }

    // --- Floating particles ---
    spawn_particles(&mut commands, &mut meshes, &mut materials);

    // --- Central holographic pillar ---
    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(4.0, 200.0).mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            emissive: LinearRgba::rgb(2.0, 4.0, 8.0),
            base_color: Color::srgba(0.1, 0.2, 0.4, 0.3),
            alpha_mode: AlphaMode::Blend,
            ..default()
        })),
        Transform::from_translation(Vec3::new(0.0, 100.0, 0.0)),
        ModeEntity,
    ));
}

fn spawn_grid_floor(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(GRID_SIZE * 0.5)).mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.02, 0.02, 0.03),
            metallic: 0.8,
            perceptual_roughness: 0.3,
            ..default()
        })),
        Transform::from_translation(Vec3::ZERO),
        ModeEntity,
        GridFloor,
    ));

    let line_material = materials.add(StandardMaterial {
        emissive: LinearRgba::rgb(0.5, 1.0, 2.0),
        base_color: Color::BLACK,
        ..default()
    });
    let thin_box = meshes.add(Cuboid::new(GRID_SIZE, 0.3, 0.5).mesh());
    let thin_box_z = meshes.add(Cuboid::new(0.5, 0.3, GRID_SIZE).mesh());

    let spacing = GRID_SIZE / GRID_LINES as f32;
    let half = GRID_SIZE * 0.5;

    for i in 0..=GRID_LINES {
        let offset = -half + i as f32 * spacing;
        commands.spawn((
            Mesh3d(thin_box.clone()),
            MeshMaterial3d(line_material.clone()),
            Transform::from_translation(Vec3::new(0.0, 0.2, offset)),
            ModeEntity,
        ));
        commands.spawn((
            Mesh3d(thin_box_z.clone()),
            MeshMaterial3d(line_material.clone()),
            Transform::from_translation(Vec3::new(offset, 0.2, 0.0)),
            ModeEntity,
        ));
    }
}

fn spawn_particles(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
) {
    let particle_mesh = meshes.add(Sphere::new(0.8).mesh().ico(1).unwrap());
    let particle_material = materials.add(StandardMaterial {
        emissive: LinearRgba::rgb(3.0, 5.0, 8.0),
        base_color: Color::BLACK,
        ..default()
    });

    for i in 0..PARTICLE_COUNT {
        let phase = i as f32 / PARTICLE_COUNT as f32 * std::f32::consts::TAU;
        let radius = 100.0 + (i as f32 * 7.3) % 400.0;
        let angle = phase * 3.7;
        let base_y = 20.0 + (i as f32 * 13.1) % 180.0;
        let x = radius * angle.cos();
        let z = radius * angle.sin();

        commands.spawn((
            Mesh3d(particle_mesh.clone()),
            MeshMaterial3d(particle_material.clone()),
            Transform::from_translation(Vec3::new(x, base_y, z))
                .with_scale(Vec3::splat(0.3 + (i as f32 * 0.37) % 1.0)),
            ModeEntity,
            DeckParticle { base_y, phase },
        ));
    }
}

// ---------------------------------------------------------------------------
// Orient terminals to face center after spawning
// ---------------------------------------------------------------------------

pub fn orient_deck_terminals(
    mut new_terminals: Query<
        (Entity, &mut Transform),
        (Added<Terminal>, With<Terminal3d>, Without<DeckOriented>),
    >,
    deck_camera: Query<(), With<DeckOrbitController>>,
    mut commands: Commands,
) {
    if deck_camera.is_empty() {
        return;
    }

    for (entity, mut transform) in new_terminals.iter_mut() {
        let pos = transform.translation;
        let look_target = Vec3::new(0.0, TERMINAL_Y * 0.8, 0.0);
        let base_rotation = Transform::from_translation(pos)
            .looking_at(look_target, Vec3::Y)
            .rotation;
        *transform = Transform::from_translation(pos)
            .with_rotation(base_rotation * Quat::from_rotation_x(-TERMINAL_TILT));
        commands.entity(entity).insert(DeckOriented);
    }
}

// ---------------------------------------------------------------------------
// Camera orbit
// ---------------------------------------------------------------------------

fn deck_orbit_rotate(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    mut query: Query<&mut DeckOrbitController>,
) {
    let Ok(window) = windows.single() else { return };
    let rotating = mouse.pressed(MouseButton::Right);

    for mut ctrl in query.iter_mut() {
        if rotating {
            if let Some(cursor_pos) = window.cursor_position() {
                if let Some(last) = ctrl.last_cursor_pos {
                    let delta = cursor_pos - last;
                    ctrl.target_yaw -= delta.x * ctrl.rotate_sensitivity;
                    // FIX: Inverted pitch — drag up = look up
                    ctrl.target_pitch -= delta.y * ctrl.rotate_sensitivity;
                    ctrl.target_pitch = ctrl.target_pitch.clamp(
                        -std::f32::consts::FRAC_PI_2 + 0.05,
                        std::f32::consts::FRAC_PI_2 - 0.05,
                    );
                }
                ctrl.last_cursor_pos = Some(cursor_pos);
            }
        } else {
            ctrl.last_cursor_pos = None;
        }
    }
}

fn deck_orbit_zoom(
    mut scroll_events: MessageReader<MouseWheel>,
    mut query: Query<&mut DeckOrbitController>,
) {
    let scroll: f32 = scroll_events.read().map(|e| e.y).sum();
    if scroll == 0.0 {
        return;
    }
    for mut ctrl in query.iter_mut() {
        let factor = (-scroll * ctrl.zoom_sensitivity).exp();
        ctrl.target_distance =
            (ctrl.target_distance * factor).clamp(ctrl.min_distance, ctrl.max_distance);
    }
}

fn deck_orbit_pan(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    mut query: Query<(&mut DeckOrbitController, &Transform)>,
) {
    let Ok(window) = windows.single() else { return };
    let panning = mouse.pressed(MouseButton::Middle);

    for (mut ctrl, transform) in query.iter_mut() {
        if panning {
            if let Some(cursor_pos) = window.cursor_position() {
                if let Some(last) = ctrl.last_middle_pos {
                    let delta = cursor_pos - last;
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

fn deck_orbit_interpolation(
    time: Res<Time>,
    mut query: Query<(&mut DeckOrbitController, &mut Transform)>,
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

// ---------------------------------------------------------------------------
// Click-to-focus + drag-to-move terminals
// ---------------------------------------------------------------------------

struct DragState3d {
    entity: Entity,
    /// The plane normal on which we drag (terminal's forward direction).
    plane_normal: Vec3,
    /// Offset from terminal center to grab point in world space.
    grab_offset: Vec3,
}

fn deck_click_and_drag(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform), With<DeckOrbitController>>,
    terminals: Query<
        (Entity, &GlobalTransform, &TerminalDimensions),
        (With<Terminal>, With<Terminal3d>, Without<TerminalExited>, Without<TerminalClosing>),
    >,
    focused: Query<Entity, With<TerminalFocused>>,
    mut transforms: Query<&mut Transform, With<Terminal>>,
    mut commands: Commands,
    mut drag_state: Local<Option<DragState3d>>,
) {
    let Ok(window) = windows.single() else { return };
    let Some(cursor_pos) = window.cursor_position() else { return };
    let Ok((camera, camera_gt)) = cameras.single() else { return };

    // On release, end drag.
    if mouse.just_released(MouseButton::Left) {
        *drag_state = None;
        return;
    }

    let Some(ray) = camera.viewport_to_world(camera_gt, cursor_pos).ok() else {
        return;
    };

    // On click: find closest terminal hit, focus it, start drag.
    if mouse.just_pressed(MouseButton::Left) {
        let mut closest: Option<(Entity, f32, Vec3, Vec3)> = None; // (entity, t, hit, normal)

        for (entity, global_transform, dims) in terminals.iter() {
            let half_w = dims.cols as f32 * dims.cell_width * 0.5;
            let half_h = dims.rows as f32 * dims.cell_height * 0.5;
            let normal = global_transform.forward().as_vec3();
            let plane_origin = global_transform.translation();
            let denom = ray.direction.dot(normal);
            if denom.abs() < 1e-6 {
                continue;
            }
            let t = (plane_origin - ray.origin).dot(normal) / denom;
            if t < 0.0 {
                continue;
            }
            let hit = ray.origin + ray.direction * t;
            let local = global_transform.affine().inverse().transform_point3(hit);
            if local.x.abs() <= half_w && local.y.abs() <= half_h {
                if closest.map_or(true, |(_, best_t, _, _)| t < best_t) {
                    closest = Some((entity, t, hit, normal));
                }
            }
        }

        if let Some((entity, _, hit, plane_normal)) = closest {
            // Focus
            for focused_entity in focused.iter() {
                if focused_entity != entity {
                    commands.entity(focused_entity).remove::<TerminalFocused>();
                }
            }
            commands.entity(entity).insert(TerminalFocused);

            // Start drag
            if let Ok(tf) = transforms.get(entity) {
                let grab_offset = tf.translation - hit;
                *drag_state = Some(DragState3d {
                    entity,
                    plane_normal,
                    grab_offset,
                });
            }
        }
        return;
    }

    // Continue drag while held.
    if mouse.pressed(MouseButton::Left) {
        if let Some(ref state) = *drag_state {
            // Intersect ray with the drag plane.
            let plane_origin = transforms
                .get(state.entity)
                .map(|tf| tf.translation)
                .unwrap_or_default();
            let denom = ray.direction.dot(state.plane_normal);
            if denom.abs() > 1e-6 {
                let t = (plane_origin - ray.origin).dot(state.plane_normal) / denom;
                if t > 0.0 {
                    let hit = ray.origin + ray.direction * t;
                    let new_pos = hit + state.grab_offset;
                    if let Ok(mut transform) = transforms.get_mut(state.entity) {
                        transform.translation = new_pos;
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Mark new terminals as 3D in deck mode
// ---------------------------------------------------------------------------

fn mark_terminals_3d_deck(
    new_terminals: Query<Entity, (Added<Terminal>, Without<Terminal3d>)>,
    deck_camera: Query<(), With<DeckOrbitController>>,
    mut commands: Commands,
) {
    if deck_camera.is_empty() {
        return;
    }
    for entity in new_terminals.iter() {
        commands.entity(entity).insert(Terminal3d);
    }
}

// ---------------------------------------------------------------------------
// Focus ring — glowing border around the active terminal
// ---------------------------------------------------------------------------

fn update_focus_ring(
    focused: Query<(Entity, &Transform, &TerminalDimensions), (With<Terminal>, With<TerminalFocused>)>,
    mut ring: Query<&mut Transform, (With<FocusRing>, Without<Terminal>)>,
    time: Res<Time>,
) {
    let Ok(mut ring_tf) = ring.single_mut() else { return };

    if let Some((_, terminal_tf, dims)) = focused.iter().next() {
        let w = dims.cols as f32 * dims.cell_width + 12.0;
        let h = dims.rows as f32 * dims.cell_height + 12.0;
        // Pulse scale gently
        let pulse = 1.0 + (time.elapsed_secs() * 2.5).sin() * 0.02;

        ring_tf.translation = terminal_tf.translation;
        ring_tf.rotation = terminal_tf.rotation;
        // Move slightly forward (toward the camera) so it's visible
        ring_tf.translation += terminal_tf.forward() * 1.0;
        ring_tf.scale = Vec3::new(w * pulse, h * pulse, 1.0);
    } else {
        // No focused terminal — hide the ring
        ring_tf.scale = Vec3::ZERO;
    }
}

// ---------------------------------------------------------------------------
// Station labels — screen-space UI positioned from 3D world coords
// ---------------------------------------------------------------------------

fn update_station_labels(
    cameras: Query<(&Camera, &GlobalTransform), With<DeckOrbitController>>,
    mut labels: Query<(&StationLabel, &mut Node, &mut Visibility)>,
) {
    let Ok((camera, camera_gt)) = cameras.single() else { return };

    for (label, mut node, mut vis) in labels.iter_mut() {
        if let Ok(ndc) = camera.world_to_viewport(camera_gt, label.world_pos) {
            *vis = Visibility::Inherited;
            node.left = Val::Px(ndc.x - 20.0);
            node.top = Val::Px(ndc.y - 10.0);
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

// ---------------------------------------------------------------------------
// Animations
// ---------------------------------------------------------------------------

fn animate_focused_glow(
    focused: Query<Entity, With<TerminalFocused>>,
    terminals: Query<(Entity, &Transform), With<Terminal>>,
    mut lights: Query<(&mut PointLight, &Transform), (With<StationAccent>, Without<Terminal>)>,
    time: Res<Time>,
) {
    let focused_entity = focused.iter().next();
    let t = time.elapsed_secs();

    let focused_pos = focused_entity
        .and_then(|e| terminals.get(e).ok())
        .map(|(_, tf)| tf.translation);

    for (mut light, light_tf) in lights.iter_mut() {
        let target_intensity = if let Some(fp) = focused_pos {
            let dist = light_tf.translation.distance(fp);
            if dist < 100.0 {
                15000.0 + (t * 3.0).sin() * 2000.0
            } else {
                5000.0
            }
        } else {
            5000.0
        };

        light.intensity += (target_intensity - light.intensity) * time.delta_secs() * 5.0;
    }
}

fn animate_particles(
    time: Res<Time>,
    mut particles: Query<(&mut Transform, &DeckParticle)>,
) {
    let t = time.elapsed_secs();
    for (mut transform, particle) in particles.iter_mut() {
        let y_offset = (t * 0.3 + particle.phase).sin() * 15.0;
        let x_drift = (t * 0.1 + particle.phase * 2.0).cos() * 5.0;
        let z_drift = (t * 0.15 + particle.phase * 1.5).sin() * 5.0;

        transform.translation.y = particle.base_y + y_offset;
        transform.translation.x += x_drift * time.delta_secs();
        transform.translation.z += z_drift * time.delta_secs();

        let max_range = 600.0;
        if transform.translation.x.abs() > max_range {
            transform.translation.x *= -0.8;
        }
        if transform.translation.z.abs() > max_range {
            transform.translation.z *= -0.8;
        }
    }
}

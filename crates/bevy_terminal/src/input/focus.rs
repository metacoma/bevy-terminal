use bevy::prelude::*;

use crate::components::{Terminal, TerminalDimensions, TerminalFocused};

/// System that handles click-to-focus for terminals.
pub fn terminal_click_focus_system(
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera_query: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    terminals: Query<(Entity, &Transform, &TerminalDimensions), With<Terminal>>,
    focused: Query<Entity, With<TerminalFocused>>,
    mut commands: Commands,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }

    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };

    let (camera, camera_transform) = *camera_query;
    let Ok(world_pos) = camera.viewport_to_world_2d(camera_transform, cursor_pos) else {
        return;
    };

    for (entity, transform, dims) in terminals.iter() {
        let half_w = dims.cols as f32 * dims.cell_width * 0.5;
        let half_h = dims.rows as f32 * dims.cell_height * 0.5;
        let pos = transform.translation.truncate();

        if world_pos.x >= pos.x - half_w
            && world_pos.x <= pos.x + half_w
            && world_pos.y >= pos.y - half_h
            && world_pos.y <= pos.y + half_h
        {
            for focused_entity in focused.iter() {
                if focused_entity != entity {
                    commands.entity(focused_entity).remove::<TerminalFocused>();
                }
            }
            commands.entity(entity).insert(TerminalFocused);
            return;
        }
    }
}

/// System that cycles focus between terminals with Ctrl+Tab.
pub fn terminal_cycle_focus_system(
    keys: Res<ButtonInput<KeyCode>>,
    terminals: Query<Entity, With<Terminal>>,
    focused: Query<Entity, With<TerminalFocused>>,
    mut commands: Commands,
) {
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    if !ctrl || !keys.just_pressed(KeyCode::Tab) {
        return;
    }

    let mut entities: Vec<Entity> = terminals.iter().collect();
    if entities.len() < 2 {
        return;
    }
    entities.sort();

    let current = focused.single().ok();
    let current_idx = current.and_then(|e| entities.iter().position(|&t| t == e));
    let next_idx = match current_idx {
        Some(idx) => (idx + 1) % entities.len(),
        None => 0,
    };

    if let Some(current_entity) = current {
        commands.entity(current_entity).remove::<TerminalFocused>();
    }
    commands.entity(entities[next_idx]).insert(TerminalFocused);
}

/// System that auto-focuses the first terminal if no terminal currently has focus.
pub fn terminal_auto_focus_system(
    terminals: Query<Entity, With<Terminal>>,
    focused: Query<Entity, With<TerminalFocused>>,
    mut commands: Commands,
) {
    if !focused.is_empty() {
        return;
    }
    // Focus the first terminal found (if any).
    if let Some(entity) = terminals.iter().next() {
        commands.entity(entity).insert(TerminalFocused);
    }
}

/// Returns true if Ctrl+Tab was just pressed (used by keyboard_input_system to skip forwarding).
pub fn is_ctrl_tab(keys: &ButtonInput<KeyCode>) -> bool {
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    ctrl && keys.just_pressed(KeyCode::Tab)
}

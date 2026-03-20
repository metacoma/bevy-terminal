use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Direction, Line, Point};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use bevy::input::mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel};
use bevy::input::ButtonState;
use bevy::prelude::*;

use crate::components::{
    TerminalBackendId, TerminalDimensions, TerminalDirty, TerminalFocused,
};
use crate::pty::TerminalInstances;

/// Tracks whether a mouse drag selection is in progress.
#[derive(Resource, Default)]
pub struct MouseSelectionState {
    /// True while the left mouse button is held and a selection is active.
    dragging: bool,
}

/// System that handles mouse press/drag/release for text selection on the focused terminal.
#[allow(clippy::too_many_arguments)]
pub fn mouse_selection_system(
    mut button_events: MessageReader<MouseButtonInput>,
    mut state: ResMut<MouseSelectionState>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    focused_query: Query<
        (&TerminalBackendId, &TerminalDimensions, &GlobalTransform),
        With<TerminalFocused>,
    >,
    instances: Res<TerminalInstances>,
    mut commands: Commands,
    focused_entities: Query<Entity, With<TerminalFocused>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let Ok((camera, camera_transform)) = cameras.single() else {
        return;
    };
    let Ok((backend_id, dimensions, terminal_transform)) = focused_query.single() else {
        return;
    };
    let Ok(entity) = focused_entities.single() else {
        return;
    };
    let Some(backend) = instances.get(backend_id.0) else {
        return;
    };

    for event in button_events.read() {
        if event.button != MouseButton::Left {
            continue;
        }

        match event.state {
            ButtonState::Pressed => {
                let Some(grid_pos) =
                    cursor_to_grid(window, camera, camera_transform, terminal_transform, dimensions)
                else {
                    continue;
                };

                let Some(mut term) = backend.term.try_lock_unfair() else {
                    continue;
                };

                let point = Point::new(Line(grid_pos.row as i32), Column(grid_pos.col));
                let side = if grid_pos.fract_x < 0.5 {
                    Direction::Left
                } else {
                    Direction::Right
                };

                term.selection = Some(Selection::new(SelectionType::Simple, point, side));
                state.dragging = true;
                drop(term);

                commands.entity(entity).insert(TerminalDirty);
            }
            ButtonState::Released => {
                state.dragging = false;
                // Selection stays until next click or cleared programmatically.
            }
        }
    }

    // Handle drag: if dragging, update selection with current cursor position each frame.
    if state.dragging {
        let Some(grid_pos) =
            cursor_to_grid(window, camera, camera_transform, terminal_transform, dimensions)
        else {
            return;
        };

        let Some(mut term) = backend.term.try_lock_unfair() else {
            return;
        };

        let point = Point::new(Line(grid_pos.row as i32), Column(grid_pos.col));
        let side = if grid_pos.fract_x < 0.5 {
            Direction::Left
        } else {
            Direction::Right
        };

        if let Some(ref mut sel) = term.selection {
            sel.update(point, side);
        }
        drop(term);

        commands.entity(entity).insert(TerminalDirty);
    }
}

/// System that handles mouse wheel scrollback on the focused terminal.
pub fn mouse_scroll_system(
    mut scroll_events: MessageReader<MouseWheel>,
    focused_query: Query<(&TerminalBackendId, Entity), With<TerminalFocused>>,
    instances: Res<TerminalInstances>,
    mut commands: Commands,
) {
    let Ok((backend_id, entity)) = focused_query.single() else {
        return;
    };
    let Some(backend) = instances.get(backend_id.0) else {
        return;
    };

    for event in scroll_events.read() {
        let lines = match event.unit {
            MouseScrollUnit::Line => event.y as i32,
            MouseScrollUnit::Pixel => {
                // Convert pixels to approximate line count (assume ~16px per line).
                (event.y / 16.0) as i32
            }
        };

        if lines == 0 {
            continue;
        }

        let Some(mut term) = backend.term.try_lock_unfair() else {
            continue;
        };

        let mode = *term.mode();

        // Don't scroll if in alt screen mode or mouse reporting mode.
        if mode.contains(TermMode::ALT_SCREEN) || mode.intersects(TermMode::MOUSE_MODE) {
            continue;
        }

        term.scroll_display(Scroll::Delta(lines));
        drop(term);

        commands.entity(entity).insert(TerminalDirty);
    }
}

/// Result of converting screen cursor position to terminal grid coordinates.
struct GridPosition {
    col: usize,
    row: usize,
    /// Fractional x within the cell (0.0=left edge, 1.0=right edge).
    fract_x: f32,
}

/// Convert the window cursor position to terminal grid coordinates.
fn cursor_to_grid(
    window: &Window,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    terminal_transform: &GlobalTransform,
    dimensions: &TerminalDimensions,
) -> Option<GridPosition> {
    let cursor_pos = window.cursor_position()?;
    let world_pos = camera
        .viewport_to_world_2d(camera_transform, cursor_pos)
        .ok()?;

    // Compute terminal pixel dimensions.
    let term_width = dimensions.cols as f32 * dimensions.cell_width;
    let term_height = dimensions.rows as f32 * dimensions.cell_height;

    // Terminal origin is at its Transform translation; the mesh is centered,
    // so the top-left corner is at (translation.x - width/2, translation.y + height/2).
    let term_origin = terminal_transform.translation().truncate();
    let local_x = world_pos.x - (term_origin.x - term_width / 2.0);
    let local_y = (term_origin.y + term_height / 2.0) - world_pos.y;

    // Bounds check.
    if local_x < 0.0 || local_y < 0.0 || local_x >= term_width || local_y >= term_height {
        return None;
    }

    let col_f = local_x / dimensions.cell_width;
    let row_f = local_y / dimensions.cell_height;

    let col = (col_f as usize).min(dimensions.cols as usize - 1);
    let row = (row_f as usize).min(dimensions.rows as usize - 1);
    let fract_x = col_f - col_f.floor();

    Some(GridPosition {
        col,
        row,
        fract_x,
    })
}

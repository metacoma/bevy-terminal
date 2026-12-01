use alacritty_terminal::event::WindowSize;
use alacritty_terminal::event_loop::Msg;
use alacritty_terminal::grid::Dimensions;
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use bevy::window::PrimaryWindow;

use crate::components::*;
use crate::pty::TerminalInstances;
use crate::render::atlas::GlyphAtlas;
use crate::render::cell_buffer::PackedCell;
use crate::render::material::TerminalMaterial;
use crate::render::systems::TerminalSsboHandle;

/// Newtype implementing `Dimensions` for `Term::resize()`.
pub struct ResizeTermSize {
    pub screen_lines: usize,
    pub columns: usize,
}

impl Dimensions for ResizeTermSize {
    fn total_lines(&self) -> usize {
        self.screen_lines
    }

    fn screen_lines(&self) -> usize {
        self.screen_lines
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

/// System that detects window resize and updates terminal dimensions, PTY size,
/// SSBO, material params, and mesh to match.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn terminal_resize_system(
    mut query: Query<
        (
            Entity,
            &mut TerminalDimensions,
            &TerminalBackendId,
            &TerminalSsboHandle,
            &MeshMaterial2d<TerminalMaterial>,
            &Mesh2d,
        ),
        With<Terminal>,
    >,
    windows: Query<&Window, With<PrimaryWindow>>,
    instances: Res<TerminalInstances>,
    mut last_window_size: Local<(f32, f32)>,
    atlas: Res<GlyphAtlas>,
    mut ssbo_assets: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<TerminalMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    let Ok(window) = windows.single() else {
        return;
    };

    let win_width = window.width();
    let win_height = window.height();

    // Skip if window size hasn't changed.
    if (win_width - last_window_size.0).abs() < 0.5
        && (win_height - last_window_size.1).abs() < 0.5
    {
        return;
    }
    *last_window_size = (win_width, win_height);

    for (entity, mut dims, backend_id, ssbo_handle, mat_handle, mesh_handle) in query.iter_mut() {
        let cell_width = atlas.metrics.cell_width.ceil();
        let cell_height = atlas.metrics.cell_height.ceil();

        // Calculate new grid dimensions from window size.
        let new_cols = (win_width / cell_width).floor().max(1.0) as u32;
        let new_rows = (win_height / cell_height).floor().max(1.0) as u32;

        // Skip if dimensions haven't actually changed.
        if new_cols == dims.cols && new_rows == dims.rows {
            continue;
        }

        // 1. Update the TerminalDimensions component.
        dims.cols = new_cols;
        dims.rows = new_rows;
        dims.cell_width = cell_width;
        dims.cell_height = cell_height;

        // 2. Resize the terminal backend (Term + PTY).
        if let Some(backend) = instances.get(backend_id.0) {
            if let Some(mut term) = backend.term.try_lock_unfair() {
                let new_size = ResizeTermSize {
                    screen_lines: new_rows as usize,
                    columns: new_cols as usize,
                };
                term.resize(new_size);
            }

            // Send resize to PTY via the event loop.
            let window_size = WindowSize {
                num_lines: new_rows as u16,
                num_cols: new_cols as u16,
                cell_width: cell_width as u16,
                cell_height: cell_height as u16,
            };
            if let Err(e) = backend.sender.send(Msg::Resize(window_size)) {
                log::debug!("Failed to send resize to PTY: {e}");
            }
        }

        // 3. Recreate the SSBO with new size.
        let total_cells = (new_cols * new_rows) as usize;
        let empty_cells = vec![PackedCell::default(); total_cells];
        let words: Vec<u32> =
            bytemuck::cast_slice::<PackedCell, u32>(&empty_cells).to_vec();
        if let Some(mut ssbo) = ssbo_assets.get_mut(&ssbo_handle.0) {
            ssbo.clear();
            ssbo.extend(words);
        }

        // 4. Update material params (grid_size, cell_pixel_size).
        let atlas_pixel_w = atlas.atlas_cols as f32 * atlas.metrics.cell_width.ceil();
        let atlas_pixel_h = atlas.atlas_rows as f32 * atlas.metrics.cell_height.ceil();
        if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
            mat.params.grid_size = UVec2::new(new_cols, new_rows);
            mat.params.cell_pixel_size = Vec2::new(cell_width, cell_height);
            mat.params.atlas_cell_size = Vec2::new(
                cell_width / atlas_pixel_w,
                cell_height / atlas_pixel_h,
            );
        }

        // 5. Recreate the mesh quad with new pixel dimensions.
        let pixel_width = new_cols as f32 * cell_width;
        let pixel_height = new_rows as f32 * cell_height;
        if let Some(mut mesh) = meshes.get_mut(&mesh_handle.0) {
            *mesh = Rectangle::new(pixel_width, pixel_height).into();
        }

        // 6. Mark terminal as dirty so it gets a full re-extract.
        commands.entity(entity).insert(TerminalDirty);
    }
}

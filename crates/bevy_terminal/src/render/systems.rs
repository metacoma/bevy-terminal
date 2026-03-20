use bevy::prelude::*;
use bevy::render::storage::ShaderStorageBuffer;

use crate::components::*;
use crate::render::atlas::GlyphAtlas;
use crate::render::cell_buffer::PackedCell;
use crate::render::material::{TerminalMaterial, TerminalRenderParams};

/// One-shot startup system: create the GlyphAtlas resource.
pub fn setup_glyph_atlas(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let font_size = 14.0;
    let atlas = GlyphAtlas::new(&mut images, font_size);
    commands.insert_resource(atlas);
}

/// System that creates Material2d meshes for newly spawned terminals that don't yet have one.
#[allow(clippy::type_complexity)]
pub fn setup_terminal_mesh(
    query: Query<(Entity, &TerminalDimensions, &TerminalCellData, &TerminalThemeData), (With<Terminal>, Without<MeshMaterial2d<TerminalMaterial>>)>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<TerminalMaterial>>,
    mut ssbo_assets: ResMut<Assets<ShaderStorageBuffer>>,
    atlas: Res<GlyphAtlas>,
) {
    for (entity, dims, cell_data, theme) in query.iter() {
        let pixel_width = dims.cols as f32 * dims.cell_width;
        let pixel_height = dims.rows as f32 * dims.cell_height;

        // Create quad mesh sized to the terminal.
        let mesh = meshes.add(Rectangle::new(pixel_width, pixel_height));

        // Create initial SSBO from cell data (or empty).
        let initial_cells = if cell_data.cells.is_empty() {
            vec![PackedCell::default(); (dims.cols * dims.rows) as usize]
        } else {
            cell_data.cells.clone()
        };
        let words: Vec<u32> = bytemuck::cast_slice::<PackedCell, u32>(&initial_cells).to_vec();
        let ssbo = ShaderStorageBuffer::from(words);
        let ssbo_handle = ssbo_assets.add(ssbo);

        let atlas_pixel_w = atlas.atlas_cols as f32 * atlas.metrics.cell_width.ceil();
        let atlas_pixel_h = atlas.atlas_rows as f32 * (atlas.metrics.cell_height).ceil();

        let material = TerminalMaterial {
            cell_buffer: ssbo_handle.clone(),
            glyph_atlas: atlas.image_handle.clone(),
            params: TerminalRenderParams {
                grid_size: UVec2::new(dims.cols, dims.rows),
                cell_pixel_size: Vec2::new(dims.cell_width, dims.cell_height),
                atlas_cell_size: Vec2::new(
                    atlas.metrics.cell_width.ceil() / atlas_pixel_w,
                    atlas.metrics.cell_height.ceil() / atlas_pixel_h,
                ),
                atlas_size: Vec2::new(atlas_pixel_w, atlas_pixel_h),
                cursor_pos: IVec2::new(cell_data.cursor_col, cell_data.cursor_row),
                cursor_style: cell_data.cursor_style,
                cursor_color: Vec4::new(
                    theme.0.cursor_color[0] as f32 / 255.0,
                    theme.0.cursor_color[1] as f32 / 255.0,
                    theme.0.cursor_color[2] as f32 / 255.0,
                    1.0,
                ),
                time: 0.0,
                selection_color: Vec4::new(
                    theme.0.selection_bg[0] as f32 / 255.0,
                    theme.0.selection_bg[1] as f32 / 255.0,
                    theme.0.selection_bg[2] as f32 / 255.0,
                    theme.0.selection_bg[3] as f32 / 255.0,
                ),
                _padding: Vec2::ZERO,
            },
        };

        let material_handle = materials.add(material);

        commands.entity(entity).insert((
            Mesh2d(mesh),
            MeshMaterial2d(material_handle),
            TerminalSsboHandle(ssbo_handle),
        ));
    }
}

/// Component to track the SSBO handle for each terminal.
#[derive(Component)]
pub struct TerminalSsboHandle(pub Handle<ShaderStorageBuffer>);

/// System that syncs dirty terminal cell data to the GPU SSBO and updates material params.
pub fn sync_terminal_to_gpu(
    query: Query<(&TerminalCellData, &TerminalSsboHandle, &MeshMaterial2d<TerminalMaterial>), With<Terminal>>,
    mut ssbo_assets: ResMut<Assets<ShaderStorageBuffer>>,
    mut materials: ResMut<Assets<TerminalMaterial>>,
    time: Res<Time>,
) {
    for (cell_data, ssbo_handle, mat_handle) in query.iter() {
        // Update SSBO data.
        if let Some(ssbo) = ssbo_assets.get_mut(&ssbo_handle.0) {
            let words: Vec<u32> = bytemuck::cast_slice::<PackedCell, u32>(&cell_data.cells).to_vec();
            ssbo.set_data(words);
        }

        // Update material params (cursor, time).
        if let Some(mat) = materials.get_mut(&mat_handle.0) {
            mat.params.cursor_pos = IVec2::new(cell_data.cursor_col, cell_data.cursor_row);
            mat.params.cursor_style = cell_data.cursor_style;
            mat.params.time = time.elapsed_secs();
        }
    }
}

use bevy::pbr::MeshMaterial3d;
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;

use crate::components::*;
use crate::render::atlas::GlyphAtlas;
use crate::render::cell_buffer::PackedCell;
use crate::render::material::{TerminalMaterial, TerminalRenderParams};
use crate::render::material3d::TerminalMaterial3d;

const BORDER_PADDING: f32 = 4.0;
const BORDER_COLOR_FOCUSED: Color = Color::srgba(0.3, 0.5, 0.8, 0.8);
const BORDER_COLOR_UNFOCUSED: Color = Color::srgba(0.2, 0.2, 0.25, 0.4);

/// One-shot startup system: create the GlyphAtlas resource.
pub fn setup_glyph_atlas(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    default_config: Res<crate::config::DefaultTerminalConfig>,
) {
    let font_size = default_config.0.font_size;
    let atlas = GlyphAtlas::new(&mut images, font_size);
    commands.insert_resource(atlas);
}

/// System that creates Material2d meshes for newly spawned terminals that don't yet have one.
/// Skips terminals marked with `Terminal3d` (those use a separate 3D mesh setup).
#[allow(clippy::type_complexity)]
pub fn setup_terminal_mesh(
    query: Query<
        (Entity, &TerminalDimensions, &TerminalCellData, &TerminalThemeData),
        (With<Terminal>, Without<MeshMaterial2d<TerminalMaterial>>, Without<Terminal3d>),
    >,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<TerminalMaterial>>,
    mut ssbo_assets: ResMut<Assets<ShaderBuffer>>,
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
        let ssbo = ShaderBuffer::from(words);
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
pub struct TerminalSsboHandle(pub Handle<ShaderBuffer>);

/// System that spawns border sprites for newly meshed terminals (2D only).
#[allow(clippy::type_complexity)]
pub fn spawn_terminal_borders(
    query: Query<(Entity, &TerminalDimensions), (With<Terminal>, With<Mesh2d>, Without<TerminalBorder>, Without<Terminal3d>)>,
    mut commands: Commands,
) {
    for (entity, dims) in query.iter() {
        let pixel_width = dims.cols as f32 * dims.cell_width;
        let pixel_height = dims.rows as f32 * dims.cell_height;

        let border_entity = commands
            .spawn((
                Sprite::from_color(
                    BORDER_COLOR_UNFOCUSED,
                    Vec2::new(
                        pixel_width + BORDER_PADDING * 2.0,
                        pixel_height + BORDER_PADDING * 2.0,
                    ),
                ),
                Transform::from_translation(Vec3::new(0.0, 0.0, -1.0)),
            ))
            .id();

        commands.entity(entity).insert(TerminalBorder(border_entity));
    }
}

/// System that updates border color and position based on focus state.
pub fn update_focus_indicator_system(
    terminals: Query<(&TerminalBorder, &Transform, Has<TerminalFocused>), With<Terminal>>,
    mut borders: Query<(&mut Sprite, &mut Transform), Without<Terminal>>,
) {
    for (border, terminal_transform, is_focused) in terminals.iter() {
        let Ok((mut sprite, mut border_transform)) = borders.get_mut(border.0) else {
            continue;
        };
        border_transform.translation = terminal_transform.translation;
        border_transform.translation.z = terminal_transform.translation.z - 1.0;
        border_transform.scale = terminal_transform.scale;

        sprite.color = if is_focused {
            BORDER_COLOR_FOCUSED
        } else {
            BORDER_COLOR_UNFOCUSED
        };
    }
}

/// System that syncs dirty terminal cell data to the GPU SSBO.
/// Only runs when TerminalCellData has changed (via Bevy change detection).
#[allow(clippy::type_complexity)]
pub fn sync_terminal_to_gpu(
    query: Query<
        (
            &TerminalCellData,
            &TerminalSsboHandle,
            &MeshMaterial2d<TerminalMaterial>,
        ),
        (With<Terminal>, Changed<TerminalCellData>),
    >,
    mut ssbo_assets: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<TerminalMaterial>>,
    atlas: Res<GlyphAtlas>,
) {
    for (cell_data, ssbo_handle, mat_handle) in query.iter() {
        if let Some(mut ssbo) = ssbo_assets.get_mut(&ssbo_handle.0) {
            let words: Vec<u32> =
                bytemuck::cast_slice::<PackedCell, u32>(&cell_data.cells).to_vec();
            ssbo.clear();
            ssbo.extend(words);
        }

        if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
            mat.params.cursor_pos = IVec2::new(cell_data.cursor_col, cell_data.cursor_row);
            mat.params.cursor_style = cell_data.cursor_style;
            // Update atlas UV params in case the atlas grew since the material was created.
            let atlas_pixel_w = atlas.atlas_cols as f32 * atlas.metrics.cell_width.ceil();
            let atlas_pixel_h = atlas.atlas_rows as f32 * atlas.metrics.cell_height.ceil();
            mat.params.atlas_cell_size = Vec2::new(
                atlas.metrics.cell_width.ceil() / atlas_pixel_w,
                atlas.metrics.cell_height.ceil() / atlas_pixel_h,
            );
            mat.params.atlas_size = Vec2::new(atlas_pixel_w, atlas_pixel_h);
        }
    }
}

/// System that updates the time uniform for cursor blinking (runs every frame).
pub fn update_terminal_time(
    query: Query<&MeshMaterial2d<TerminalMaterial>, With<Terminal>>,
    mut materials: ResMut<Assets<TerminalMaterial>>,
    time: Res<Time>,
) {
    for mat_handle in query.iter() {
        if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
            mat.params.time = time.elapsed_secs();
        }
    }
}

// ---------------------------------------------------------------------------
// 3D terminal rendering systems
// ---------------------------------------------------------------------------

/// System that creates Mesh3d + TerminalMaterial3d for terminals marked with Terminal3d.
#[allow(clippy::type_complexity)]
pub fn setup_terminal_mesh_3d(
    query: Query<
        (Entity, &TerminalDimensions, &TerminalCellData, &TerminalThemeData),
        (With<Terminal>, With<Terminal3d>, Without<MeshMaterial3d<TerminalMaterial3d>>),
    >,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<TerminalMaterial3d>>,
    mut ssbo_assets: ResMut<Assets<ShaderBuffer>>,
    atlas: Res<GlyphAtlas>,
) {
    for (entity, dims, cell_data, theme) in query.iter() {
        let pixel_width = dims.cols as f32 * dims.cell_width;
        let pixel_height = dims.rows as f32 * dims.cell_height;

        let mesh = meshes.add(Rectangle::new(pixel_width, pixel_height));

        let initial_cells = if cell_data.cells.is_empty() {
            vec![PackedCell::default(); (dims.cols * dims.rows) as usize]
        } else {
            cell_data.cells.clone()
        };
        let words: Vec<u32> = bytemuck::cast_slice::<PackedCell, u32>(&initial_cells).to_vec();
        let ssbo = ShaderBuffer::from(words);
        let ssbo_handle = ssbo_assets.add(ssbo);

        let atlas_pixel_w = atlas.atlas_cols as f32 * atlas.metrics.cell_width.ceil();
        let atlas_pixel_h = atlas.atlas_rows as f32 * (atlas.metrics.cell_height).ceil();

        let material = TerminalMaterial3d {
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
            Mesh3d(mesh),
            MeshMaterial3d(material_handle),
            TerminalSsboHandle(ssbo_handle),
        ));
    }
}

/// System that syncs dirty Terminal3d cell data to the GPU SSBO.
#[allow(clippy::type_complexity)]
pub fn sync_terminal_to_gpu_3d(
    query: Query<
        (
            &TerminalCellData,
            &TerminalSsboHandle,
            &MeshMaterial3d<TerminalMaterial3d>,
        ),
        (With<Terminal>, With<Terminal3d>, Changed<TerminalCellData>),
    >,
    mut ssbo_assets: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<TerminalMaterial3d>>,
    atlas: Res<GlyphAtlas>,
) {
    for (cell_data, ssbo_handle, mat_handle) in query.iter() {
        if let Some(mut ssbo) = ssbo_assets.get_mut(&ssbo_handle.0) {
            let words: Vec<u32> =
                bytemuck::cast_slice::<PackedCell, u32>(&cell_data.cells).to_vec();
            ssbo.clear();
            ssbo.extend(words);
        }

        if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
            mat.params.cursor_pos = IVec2::new(cell_data.cursor_col, cell_data.cursor_row);
            mat.params.cursor_style = cell_data.cursor_style;
            let atlas_pixel_w = atlas.atlas_cols as f32 * atlas.metrics.cell_width.ceil();
            let atlas_pixel_h = atlas.atlas_rows as f32 * atlas.metrics.cell_height.ceil();
            mat.params.atlas_cell_size = Vec2::new(
                atlas.metrics.cell_width.ceil() / atlas_pixel_w,
                atlas.metrics.cell_height.ceil() / atlas_pixel_h,
            );
            mat.params.atlas_size = Vec2::new(atlas_pixel_w, atlas_pixel_h);
        }
    }
}

/// System that updates the time uniform on 3D terminal materials.
pub fn update_terminal_time_3d(
    query: Query<&MeshMaterial3d<TerminalMaterial3d>, (With<Terminal>, With<Terminal3d>)>,
    mut materials: ResMut<Assets<TerminalMaterial3d>>,
    time: Res<Time>,
) {
    for mat_handle in query.iter() {
        if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
            mat.params.time = time.elapsed_secs();
        }
    }
}

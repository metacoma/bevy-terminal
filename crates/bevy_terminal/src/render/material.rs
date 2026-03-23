use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::storage::ShaderStorageBuffer;
use bevy::shader::ShaderRef;
use bevy::sprite_render::Material2d;

/// 2D terminal material implementing [`Material2d`].
///
/// Binds a [`ShaderStorageBuffer`] of
/// packed cell data, a glyph atlas texture, and uniform render parameters to the
/// `terminal.wgsl` fragment shader for single-draw-call terminal rendering.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct TerminalMaterial {
    #[storage(0, read_only)]
    pub cell_buffer: Handle<ShaderStorageBuffer>,

    #[texture(1)]
    #[sampler(2)]
    pub glyph_atlas: Handle<Image>,

    #[uniform(3)]
    pub params: TerminalRenderParams,
}

/// Uniform parameters sent to the terminal fragment shader each frame.
#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct TerminalRenderParams {
    /// Grid dimensions: (cols, rows)
    pub grid_size: UVec2,
    /// Pixel size of each cell: (width, height)
    pub cell_pixel_size: Vec2,
    /// Cell size in atlas UV space
    pub atlas_cell_size: Vec2,
    /// Atlas dimensions in pixels
    pub atlas_size: Vec2,
    /// Cursor position: (col, row), (-1, -1) if hidden
    pub cursor_pos: IVec2,
    /// Cursor style: 0=hidden, 1=block, 2=bar, 3=underline, 4=hollow_block
    pub cursor_style: u32,
    /// Cursor color (RGBA)
    pub cursor_color: Vec4,
    /// Elapsed time in seconds (for cursor blink)
    pub time: f32,
    /// Selection overlay color (RGBA)
    pub selection_color: Vec4,
    /// Alignment padding
    pub _padding: Vec2,
}

impl Material2d for TerminalMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/terminal.wgsl".into()
    }
}

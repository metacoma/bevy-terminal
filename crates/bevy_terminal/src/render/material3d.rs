use bevy::pbr::Material;
use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;

use super::material::TerminalRenderParams;

/// 3D version of the terminal material, implementing `Material` (PBR pipeline)
/// instead of `Material2d`. Same bindings and shader logic, different vertex stage.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct TerminalMaterial3d {
    #[storage(100, read_only)]
    pub cell_buffer: Handle<ShaderBuffer>,

    #[texture(101)]
    #[sampler(102)]
    pub glyph_atlas: Handle<Image>,

    #[uniform(103)]
    pub params: TerminalRenderParams,
}

impl Material for TerminalMaterial3d {
    fn fragment_shader() -> ShaderRef {
        "shaders/terminal_3d.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Opaque
    }
}

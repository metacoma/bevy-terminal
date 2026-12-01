import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_render::color_operations::srgb_to_linear;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;

struct TerminalRenderParams {
    grid_size: vec2<u32>,
    cell_pixel_size: vec2<f32>,
    atlas_cell_size: vec2<f32>,
    atlas_size: vec2<f32>,
    cursor_pos: vec2<i32>,
    cursor_style: u32,
    // 4 bytes padding inserted by WGSL to align cursor_color to 16
    cursor_color: vec4<f32>,
    time: f32,
    // 12 bytes padding inserted by WGSL to align selection_color to 16
    selection_color: vec4<f32>,
    _padding: vec2<f32>,
}

// Cell flag constants - must match cell_buffer.rs
const FLAG_BOLD: u32        = 0x0001u;
const FLAG_ITALIC: u32      = 0x0002u;
const FLAG_UNDERLINE: u32   = 0x0004u;
const FLAG_STRIKETHROUGH: u32 = 0x0008u;
const FLAG_DIM: u32         = 0x0010u;
const FLAG_INVERSE: u32     = 0x0020u;
const FLAG_HIDDEN: u32      = 0x0040u;
const FLAG_WIDE_CHAR: u32   = 0x0080u;
const FLAG_WIDE_SPACER: u32 = 0x0100u;
const FLAG_SELECTED: u32    = 0x0200u;

// Underline style in bits 10-12 (3 bits): 0=none, 1=single, 2=double, 3=curly, 4=dotted, 5=dashed
const FLAG_UNDERLINE_STYLE_SHIFT: u32 = 10u;
const FLAG_UNDERLINE_STYLE_MASK: u32  = 0x1C00u;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<storage, read> cell_buffer: array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var glyph_atlas: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var glyph_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> params: TerminalRenderParams;

// Unpack RGBA from a packed u32 (little-endian: R in low bits)
fn unpack_color(packed: u32) -> vec4<f32> {
    let r = f32(packed & 0xFFu) / 255.0;
    let g = f32((packed >> 8u) & 0xFFu) / 255.0;
    let b = f32((packed >> 16u) & 0xFFu) / 255.0;
    let a = f32((packed >> 24u) & 0xFFu) / 255.0;
    // Colors are stored as sRGB bytes; convert to linear for rendering.
    return vec4<f32>(srgb_to_linear(vec3<f32>(r, g, b)), a);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let uv = mesh.uv;
    let grid = vec2<f32>(f32(params.grid_size.x), f32(params.grid_size.y));

    // Determine which cell this pixel belongs to
    let cell_coord_f = uv * grid;
    let cell_coord = vec2<u32>(u32(floor(cell_coord_f.x)), u32(floor(cell_coord_f.y)));

    // Clamp to valid range
    let col = min(cell_coord.x, params.grid_size.x - 1u);
    let row = min(cell_coord.y, params.grid_size.y - 1u);

    // UV position within this cell [0, 1)
    let in_cell_uv = fract(cell_coord_f);

    // Read the packed cell data (4 u32 words per cell)
    let cell_index = (row * params.grid_size.x + col) * 4u;
    let word0 = cell_buffer[cell_index];       // glyph_atlas_x(low16) | glyph_atlas_y(high16)
    let word1 = cell_buffer[cell_index + 1u];  // flags(low16) | pad(high16)
    let word2 = cell_buffer[cell_index + 2u];  // fg RGBA packed
    let word3 = cell_buffer[cell_index + 3u];  // bg RGBA packed

    // Unpack glyph atlas coordinates
    let glyph_x = word0 & 0xFFFFu;
    let glyph_y = (word0 >> 16u) & 0xFFFFu;
    let flags = word1 & 0xFFFFu;

    // Unpack colors
    var fg = unpack_color(word2);
    var bg = unpack_color(word3);

    // Handle INVERSE flag: swap fg and bg
    if (flags & FLAG_INVERSE) != 0u {
        let tmp = fg;
        fg = bg;
        bg = tmp;
    }

    // Handle DIM flag: darken foreground
    if (flags & FLAG_DIM) != 0u {
        fg = vec4<f32>(fg.rgb * 0.66, fg.a);
    }

    // Compute atlas UV for glyph sampling.
    // Wide characters: the glyph is rasterized into a 2-cell-wide atlas slot.
    // FLAG_WIDE_CHAR (left cell): atlas coords point to the first cell — normal sampling
    //   maps [0,1] screen -> first atlas cell (left half of glyph). No UV change needed.
    // FLAG_WIDE_SPACER (right cell): atlas coords are set to glyph_x+1 by the bridge,
    //   pointing to the second atlas cell (right half of glyph). Normal sampling works.
    let atlas_uv = (vec2<f32>(f32(glyph_x), f32(glyph_y)) + in_cell_uv) * params.atlas_cell_size;

    // Sample glyph alpha from the atlas texture
    let glyph_sample = textureSample(glyph_atlas, glyph_sampler, atlas_uv);
    var glyph_alpha = glyph_sample.a;

    // Handle HIDDEN flag: suppress glyph rendering
    if (flags & FLAG_HIDDEN) != 0u {
        glyph_alpha = 0.0;
    }

    // Mix background and foreground based on glyph alpha
    var color = mix(bg, vec4<f32>(fg.rgb, 1.0), glyph_alpha);

    // Handle underline styles (bits 10-12 encode the style)
    let underline_style = (flags >> FLAG_UNDERLINE_STYLE_SHIFT) & 0x7u;
    if underline_style > 0u {
        var underline_alpha = 0.0;
        let y = in_cell_uv.y;
        let x = in_cell_uv.x;

        switch underline_style {
            case 1u: { // Single underline
                if y > 0.875 && y < 0.9375 {
                    underline_alpha = 1.0;
                }
            }
            case 2u: { // Double underline
                if (y > 0.8125 && y < 0.84375) || (y > 0.90625 && y < 0.9375) {
                    underline_alpha = 1.0;
                }
            }
            case 3u: { // Undercurl (sin wave)
                let wave_y = 0.89 + sin(x * 3.14159 * 4.0) * 0.04;
                let dist = abs(y - wave_y);
                underline_alpha = smoothstep(0.025, 0.0, dist);
            }
            case 4u: { // Dotted underline
                let dot = step(0.5, fract(x * 4.0));
                if y > 0.875 && y < 0.9375 {
                    underline_alpha = dot;
                }
            }
            case 5u: { // Dashed underline
                let dash = step(0.33, fract(x * 2.0));
                if y > 0.875 && y < 0.9375 {
                    underline_alpha = dash;
                }
            }
            default: {}
        }

        if underline_alpha > 0.0 {
            color = mix(color, vec4<f32>(fg.rgb, 1.0), underline_alpha);
        }
    }

    // Handle strikethrough: antialiased line at the vertical center of the cell
    if (flags & FLAG_STRIKETHROUGH) != 0u {
        let dist = abs(in_cell_uv.y - 0.5);
        let strike_alpha = smoothstep(0.03, 0.0, dist);
        if strike_alpha > 0.0 {
            color = mix(color, vec4<f32>(fg.rgb, 1.0), strike_alpha);
        }
    }

    // Cursor rendering
    let cursor_col = params.cursor_pos.x;
    let cursor_row = params.cursor_pos.y;
    if cursor_col >= 0 && cursor_row >= 0
        && u32(cursor_col) == col && u32(cursor_row) == row
        && params.cursor_style > 0u {

        // Blink: visible when sin(time * 2*pi*freq) > 0. freq ~1.5 Hz.
        let blink = sin(params.time * 9.42478);
        if blink > 0.0 {
            var cursor_alpha = 0.0;
            switch params.cursor_style {
                case 1u: {
                    // Block cursor: fill entire cell
                    cursor_alpha = 1.0;
                }
                case 2u: {
                    // Bar cursor: thin vertical bar at left edge
                    if in_cell_uv.x < 0.1 {
                        cursor_alpha = 1.0;
                    }
                }
                case 3u: {
                    // Underline cursor: horizontal bar at bottom
                    if in_cell_uv.y > 0.875 {
                        cursor_alpha = 1.0;
                    }
                }
                case 4u: {
                    // HollowBlock cursor: outline only (top, bottom, left, right edges)
                    let edge_thickness = 0.08;
                    if in_cell_uv.x < edge_thickness || in_cell_uv.x > (1.0 - edge_thickness)
                        || in_cell_uv.y < edge_thickness || in_cell_uv.y > (1.0 - edge_thickness) {
                        cursor_alpha = 1.0;
                    }
                }
                default: {}
            }
            if cursor_alpha > 0.0 {
                let cursor_color = vec4<f32>(
                    srgb_to_linear(params.cursor_color.rgb),
                    params.cursor_color.a,
                );
                color = mix(color, cursor_color, cursor_alpha * cursor_color.a);
            }
        }
    }

    // Selection overlay
    if (flags & FLAG_SELECTED) != 0u {
        let selection_color = vec4<f32>(
            srgb_to_linear(params.selection_color.rgb),
            params.selection_color.a,
        );
        color = mix(color, selection_color, selection_color.a);
    }

    @if(SRGB_OUTPUT)
    color = vec4<f32>(linear_to_srgb(color.rgb), color.a);
    return color;
}

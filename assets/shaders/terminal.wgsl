#import bevy_sprite::mesh2d_vertex_output::VertexOutput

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

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<storage, read> cell_buffer: array<u32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var glyph_atlas: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var glyph_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var<uniform> params: TerminalRenderParams;

// Unpack RGBA from a packed u32 (little-endian: R in low bits)
fn unpack_color(packed: u32) -> vec4<f32> {
    let r = f32(packed & 0xFFu) / 255.0;
    let g = f32((packed >> 8u) & 0xFFu) / 255.0;
    let b = f32((packed >> 16u) & 0xFFu) / 255.0;
    let a = f32((packed >> 24u) & 0xFFu) / 255.0;
    return vec4<f32>(r, g, b, a);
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

    // Compute atlas UV for glyph sampling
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

    // Handle underline: draw a line at the bottom ~12.5% of the cell
    if (flags & FLAG_UNDERLINE) != 0u && in_cell_uv.y > 0.875 {
        color = vec4<f32>(fg.rgb, 1.0);
    }

    // Handle strikethrough: draw a line at the middle ~6% of the cell
    if (flags & FLAG_STRIKETHROUGH) != 0u && in_cell_uv.y > 0.47 && in_cell_uv.y < 0.53 {
        color = vec4<f32>(fg.rgb, 1.0);
    }

    // Cursor rendering
    let cursor_col = params.cursor_pos.x;
    let cursor_row = params.cursor_pos.y;
    if cursor_col >= 0 && cursor_row >= 0
        && u32(cursor_col) == col && u32(cursor_row) == row
        && params.cursor_style > 0u {

        // Blink: visible when sin(time * pi) > 0 (approximately half the time)
        let blink = sin(params.time * 3.14159);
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
                default: {}
            }
            if cursor_alpha > 0.0 {
                color = mix(color, params.cursor_color, cursor_alpha * params.cursor_color.a);
            }
        }
    }

    // Selection overlay
    if (flags & FLAG_SELECTED) != 0u {
        color = mix(color, params.selection_color, params.selection_color.a);
    }

    return color;
}

/// A single terminal cell packed for GPU consumption.
/// 16 bytes = 4x u32, aligned for ShaderStorageBuffer.
///
/// Layout:
///   Word 0: glyph_atlas_x (u16) | glyph_atlas_y (u16)
///   Word 1: flags (u16) | _pad (u16)
///   Word 2: fg_r (u8) | fg_g (u8) | fg_b (u8) | fg_a (u8)
///   Word 3: bg_r (u8) | bg_g (u8) | bg_b (u8) | bg_a (u8)
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PackedCell {
    pub glyph: u32,
    pub flags: u32,
    pub fg: u32,
    pub bg: u32,
}

// Cell flag constants — must match terminal.wgsl
pub const FLAG_BOLD: u16 = 0x0001;
pub const FLAG_ITALIC: u16 = 0x0002;
pub const FLAG_UNDERLINE: u16 = 0x0004;
pub const FLAG_STRIKETHROUGH: u16 = 0x0008;
pub const FLAG_DIM: u16 = 0x0010;
pub const FLAG_INVERSE: u16 = 0x0020;
pub const FLAG_HIDDEN: u16 = 0x0040;
pub const FLAG_WIDE_CHAR: u16 = 0x0080;
pub const FLAG_WIDE_SPACER: u16 = 0x0100;
pub const FLAG_SELECTED: u16 = 0x0200;

// Underline style stored in bits 10-12 (3 bits = 8 values).
// Style values: 0=none, 1=single, 2=double, 3=curly, 4=dotted, 5=dashed
pub const FLAG_UNDERLINE_STYLE_MASK: u16 = 0x1C00; // bits 10-12
pub const FLAG_UNDERLINE_STYLE_SHIFT: u16 = 10;
pub const UNDERLINE_STYLE_NONE: u16 = 0;
pub const UNDERLINE_STYLE_SINGLE: u16 = 1;
pub const UNDERLINE_STYLE_DOUBLE: u16 = 2;
pub const UNDERLINE_STYLE_CURLY: u16 = 3;
pub const UNDERLINE_STYLE_DOTTED: u16 = 4;
pub const UNDERLINE_STYLE_DASHED: u16 = 5;

impl PackedCell {
    pub fn new(atlas_x: u16, atlas_y: u16, flags: u16, fg: [u8; 4], bg: [u8; 4]) -> Self {
        Self {
            glyph: (atlas_x as u32) | ((atlas_y as u32) << 16),
            flags: flags as u32,
            fg: u32::from_le_bytes(fg),
            bg: u32::from_le_bytes(bg),
        }
    }

    pub fn atlas_x(&self) -> u16 {
        (self.glyph & 0xFFFF) as u16
    }

    pub fn atlas_y(&self) -> u16 {
        ((self.glyph >> 16) & 0xFFFF) as u16
    }
}

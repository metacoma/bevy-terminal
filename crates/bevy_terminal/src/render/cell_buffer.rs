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

// Cell flag constants — must match the bit layout in terminal.wgsl.
// Bits 0-9 are individual flags; bits 10-12 encode the underline style.

/// Bold text attribute.
pub const FLAG_BOLD: u16 = 0x0001;
/// Italic text attribute.
pub const FLAG_ITALIC: u16 = 0x0002;
/// Any underline is present (style encoded separately in bits 10-12).
pub const FLAG_UNDERLINE: u16 = 0x0004;
/// Strikethrough text decoration.
pub const FLAG_STRIKETHROUGH: u16 = 0x0008;
/// Dim / faint text intensity.
pub const FLAG_DIM: u16 = 0x0010;
/// Inverse (swap foreground and background colors).
pub const FLAG_INVERSE: u16 = 0x0020;
/// Hidden / invisible text.
pub const FLAG_HIDDEN: u16 = 0x0040;
/// First cell of a wide (double-width) character.
pub const FLAG_WIDE_CHAR: u16 = 0x0080;
/// Spacer cell following a wide character (right half).
pub const FLAG_WIDE_SPACER: u16 = 0x0100;
/// Cell is within the active mouse selection.
pub const FLAG_SELECTED: u16 = 0x0200;

/// Bit mask for the underline style field (bits 10-12, 3 bits = 8 values).
pub const FLAG_UNDERLINE_STYLE_MASK: u16 = 0x1C00;
/// Right-shift amount to extract the underline style from the flags word.
pub const FLAG_UNDERLINE_STYLE_SHIFT: u16 = 10;
/// No underline.
pub const UNDERLINE_STYLE_NONE: u16 = 0;
/// Single solid underline.
pub const UNDERLINE_STYLE_SINGLE: u16 = 1;
/// Double underline.
pub const UNDERLINE_STYLE_DOUBLE: u16 = 2;
/// Curly / wavy underline (used for spell-check).
pub const UNDERLINE_STYLE_CURLY: u16 = 3;
/// Dotted underline.
pub const UNDERLINE_STYLE_DOTTED: u16 = 4;
/// Dashed underline.
pub const UNDERLINE_STYLE_DASHED: u16 = 5;

impl PackedCell {
    /// Pack a cell for GPU upload.
    ///
    /// `atlas_x` / `atlas_y` are the glyph's column/row in the atlas grid.
    /// `flags` are a combination of `FLAG_*` constants. `fg` / `bg` are RGBA bytes.
    pub fn new(atlas_x: u16, atlas_y: u16, flags: u16, fg: [u8; 4], bg: [u8; 4]) -> Self {
        Self {
            glyph: (atlas_x as u32) | ((atlas_y as u32) << 16),
            flags: flags as u32,
            fg: u32::from_le_bytes(fg),
            bg: u32::from_le_bytes(bg),
        }
    }

    /// Extract the glyph atlas column from the packed `glyph` word (lower 16 bits).
    pub fn atlas_x(&self) -> u16 {
        (self.glyph & 0xFFFF) as u16
    }

    /// Extract the glyph atlas row from the packed `glyph` word (upper 16 bits).
    pub fn atlas_y(&self) -> u16 {
        ((self.glyph >> 16) & 0xFFFF) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_is_16_bytes() {
        assert_eq!(std::mem::size_of::<PackedCell>(), 16);
    }

    #[test]
    fn alignment_is_4() {
        assert_eq!(std::mem::align_of::<PackedCell>(), 4);
    }

    #[test]
    fn round_trip_atlas_coords() {
        let cell = PackedCell::new(42, 99, 0, [0; 4], [0; 4]);
        assert_eq!(cell.atlas_x(), 42);
        assert_eq!(cell.atlas_y(), 99);
    }

    #[test]
    fn round_trip_atlas_coords_max() {
        let cell = PackedCell::new(0xFFFF, 0xFFFF, 0, [0; 4], [0; 4]);
        assert_eq!(cell.atlas_x(), 0xFFFF);
        assert_eq!(cell.atlas_y(), 0xFFFF);
    }

    #[test]
    fn round_trip_atlas_coords_zero() {
        let cell = PackedCell::new(0, 0, 0, [0; 4], [0; 4]);
        assert_eq!(cell.atlas_x(), 0);
        assert_eq!(cell.atlas_y(), 0);
    }

    #[test]
    fn round_trip_atlas_coords_asymmetric() {
        let cell = PackedCell::new(0, 0xFFFF, 0, [0; 4], [0; 4]);
        assert_eq!(cell.atlas_x(), 0);
        assert_eq!(cell.atlas_y(), 0xFFFF);
    }

    #[test]
    fn flags_bold_italic() {
        let cell = PackedCell::new(0, 0, FLAG_BOLD | FLAG_ITALIC, [0; 4], [0; 4]);
        assert_eq!(cell.flags as u16, FLAG_BOLD | FLAG_ITALIC);
    }

    #[test]
    fn flags_all_individual() {
        let all = FLAG_BOLD | FLAG_ITALIC | FLAG_UNDERLINE | FLAG_STRIKETHROUGH
            | FLAG_DIM | FLAG_INVERSE | FLAG_HIDDEN | FLAG_WIDE_CHAR
            | FLAG_WIDE_SPACER | FLAG_SELECTED;
        let cell = PackedCell::new(0, 0, all, [0; 4], [0; 4]);
        assert_eq!(cell.flags as u16 & all, all);
    }

    #[test]
    fn flags_no_overlap_between_individual_flags() {
        let flags = [
            FLAG_BOLD, FLAG_ITALIC, FLAG_UNDERLINE, FLAG_STRIKETHROUGH,
            FLAG_DIM, FLAG_INVERSE, FLAG_HIDDEN, FLAG_WIDE_CHAR,
            FLAG_WIDE_SPACER, FLAG_SELECTED,
        ];
        for (i, &a) in flags.iter().enumerate() {
            for &b in &flags[i + 1..] {
                assert_eq!(a & b, 0, "flags 0x{a:04x} and 0x{b:04x} overlap");
            }
        }
    }

    #[test]
    fn underline_style_round_trip() {
        for style in [
            UNDERLINE_STYLE_NONE, UNDERLINE_STYLE_SINGLE, UNDERLINE_STYLE_DOUBLE,
            UNDERLINE_STYLE_CURLY, UNDERLINE_STYLE_DOTTED, UNDERLINE_STYLE_DASHED,
        ] {
            let flags = FLAG_UNDERLINE | (style << FLAG_UNDERLINE_STYLE_SHIFT);
            let cell = PackedCell::new(0, 0, flags, [0; 4], [0; 4]);
            let extracted = ((cell.flags as u16) & FLAG_UNDERLINE_STYLE_MASK) >> FLAG_UNDERLINE_STYLE_SHIFT;
            assert_eq!(extracted, style, "style {style} did not round-trip");
        }
    }

    #[test]
    fn fg_bg_round_trip() {
        let fg = [0xFF, 0x80, 0x00, 0xFF];
        let bg = [0x10, 0x20, 0x30, 0x40];
        let cell = PackedCell::new(0, 0, 0, fg, bg);
        assert_eq!(cell.fg.to_le_bytes(), fg);
        assert_eq!(cell.bg.to_le_bytes(), bg);
    }

    #[test]
    fn bytemuck_cast_produces_4_words() {
        let cell = PackedCell::new(1, 2, FLAG_BOLD as u16, [0xAA; 4], [0xBB; 4]);
        let words = bytemuck::cast_slice::<PackedCell, u32>(std::slice::from_ref(&cell));
        assert_eq!(words.len(), 4);
        assert_eq!(words[0], cell.glyph);
        assert_eq!(words[1], cell.flags);
        assert_eq!(words[2], cell.fg);
        assert_eq!(words[3], cell.bg);
    }

    #[test]
    fn default_is_all_zeros() {
        let cell = PackedCell::default();
        assert_eq!(cell.glyph, 0);
        assert_eq!(cell.flags, 0);
        assert_eq!(cell.fg, 0);
        assert_eq!(cell.bg, 0);
    }
}

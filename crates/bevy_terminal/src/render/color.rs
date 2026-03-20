use crate::config::TerminalTheme;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};

/// Convert a 256-color index (0-255) to RGB bytes.
pub fn index_to_rgb(index: u8) -> [u8; 3] {
    match index {
        // 16-231: 6x6x6 color cube
        16..=231 => {
            let ci = index - 16;
            let r = ci / 36;
            let g = (ci / 6) % 6;
            let b = ci % 6;
            let to_val = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            [to_val(r), to_val(g), to_val(b)]
        }
        // 232-255: grayscale ramp
        232..=255 => {
            let val = 8 + (index - 232) * 10;
            [val, val, val]
        }
        // 0-15: not handled here (caller should use theme.ansi_colors)
        _ => [0, 0, 0],
    }
}

fn dim(color: [u8; 3]) -> [u8; 3] {
    [
        (color[0] as f32 * 0.66) as u8,
        (color[1] as f32 * 0.66) as u8,
        (color[2] as f32 * 0.66) as u8,
    ]
}

/// Resolve an alacritty terminal color to RGB bytes.
pub fn resolve_color(color: Color, theme: &TerminalTheme, _is_fg: bool) -> [u8; 3] {
    match color {
        Color::Spec(Rgb { r, g, b }) => [r, g, b],
        Color::Named(named) => resolve_named(named, theme),
        Color::Indexed(n) => {
            if n < 16 {
                theme.ansi_colors[n as usize]
            } else {
                index_to_rgb(n)
            }
        }
    }
}

fn resolve_named(named: NamedColor, theme: &TerminalTheme) -> [u8; 3] {
    match named {
        NamedColor::Black => theme.ansi_colors[0],
        NamedColor::Red => theme.ansi_colors[1],
        NamedColor::Green => theme.ansi_colors[2],
        NamedColor::Yellow => theme.ansi_colors[3],
        NamedColor::Blue => theme.ansi_colors[4],
        NamedColor::Magenta => theme.ansi_colors[5],
        NamedColor::Cyan => theme.ansi_colors[6],
        NamedColor::White => theme.ansi_colors[7],
        NamedColor::BrightBlack => theme.ansi_colors[8],
        NamedColor::BrightRed => theme.ansi_colors[9],
        NamedColor::BrightGreen => theme.ansi_colors[10],
        NamedColor::BrightYellow => theme.ansi_colors[11],
        NamedColor::BrightBlue => theme.ansi_colors[12],
        NamedColor::BrightMagenta => theme.ansi_colors[13],
        NamedColor::BrightCyan => theme.ansi_colors[14],
        NamedColor::BrightWhite => theme.ansi_colors[15],
        NamedColor::Foreground => theme.foreground,
        NamedColor::Background => theme.background,
        NamedColor::Cursor => theme.cursor_color,
        NamedColor::DimBlack => dim(theme.ansi_colors[0]),
        NamedColor::DimRed => dim(theme.ansi_colors[1]),
        NamedColor::DimGreen => dim(theme.ansi_colors[2]),
        NamedColor::DimYellow => dim(theme.ansi_colors[3]),
        NamedColor::DimBlue => dim(theme.ansi_colors[4]),
        NamedColor::DimMagenta => dim(theme.ansi_colors[5]),
        NamedColor::DimCyan => dim(theme.ansi_colors[6]),
        NamedColor::DimWhite => dim(theme.ansi_colors[7]),
        NamedColor::BrightForeground => theme.foreground,
        NamedColor::DimForeground => dim(theme.foreground),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_theme() -> TerminalTheme {
        TerminalTheme {
            ansi_colors: [
                [0x1d, 0x1f, 0x21], // 0  black
                [0xcc, 0x66, 0x66], // 1  red
                [0xb5, 0xbd, 0x68], // 2  green
                [0xf0, 0xc6, 0x74], // 3  yellow
                [0x81, 0xa2, 0xbe], // 4  blue
                [0xb2, 0x94, 0xbb], // 5  magenta
                [0x8a, 0xbe, 0xb7], // 6  cyan
                [0xc5, 0xc8, 0xc6], // 7  white
                [0x96, 0x98, 0x96], // 8  bright black
                [0xcc, 0x66, 0x66], // 9  bright red
                [0xb5, 0xbd, 0x68], // 10 bright green
                [0xf0, 0xc6, 0x74], // 11 bright yellow
                [0x81, 0xa2, 0xbe], // 12 bright blue
                [0xb2, 0x94, 0xbb], // 13 bright magenta
                [0x8a, 0xbe, 0xb7], // 14 bright cyan
                [0xff, 0xff, 0xff], // 15 bright white
            ],
            foreground: [0xc5, 0xc8, 0xc6],
            background: [0x1d, 0x1f, 0x21],
            cursor_color: [0xc5, 0xc8, 0xc6],
            selection_bg: [0x81, 0xa2, 0xbe, 0x66],
        }
    }

    #[test]
    fn named_black() {
        let theme = test_theme();
        let result = resolve_color(Color::Named(NamedColor::Black), &theme, true);
        assert_eq!(result, theme.ansi_colors[0]);
    }

    #[test]
    fn named_foreground() {
        let theme = test_theme();
        let result = resolve_color(Color::Named(NamedColor::Foreground), &theme, true);
        assert_eq!(result, theme.foreground);
    }

    #[test]
    fn named_background() {
        let theme = test_theme();
        let result = resolve_color(Color::Named(NamedColor::Background), &theme, false);
        assert_eq!(result, theme.background);
    }

    #[test]
    fn named_cursor() {
        let theme = test_theme();
        let result = resolve_color(Color::Named(NamedColor::Cursor), &theme, true);
        assert_eq!(result, theme.cursor_color);
    }

    #[test]
    fn named_dim_black() {
        let theme = test_theme();
        let result = resolve_color(Color::Named(NamedColor::DimBlack), &theme, true);
        let expected = dim(theme.ansi_colors[0]);
        assert_eq!(result, expected);
    }

    #[test]
    fn named_bright_foreground() {
        let theme = test_theme();
        let result = resolve_color(Color::Named(NamedColor::BrightForeground), &theme, true);
        assert_eq!(result, theme.foreground);
    }

    #[test]
    fn named_dim_foreground() {
        let theme = test_theme();
        let result = resolve_color(Color::Named(NamedColor::DimForeground), &theme, true);
        let expected = dim(theme.foreground);
        assert_eq!(result, expected);
    }

    #[test]
    fn indexed_0_same_as_named_black() {
        let theme = test_theme();
        let indexed = resolve_color(Color::Indexed(0), &theme, true);
        let named = resolve_color(Color::Named(NamedColor::Black), &theme, true);
        assert_eq!(indexed, named);
    }

    #[test]
    fn indexed_15_same_as_named_bright_white() {
        let theme = test_theme();
        let indexed = resolve_color(Color::Indexed(15), &theme, true);
        let named = resolve_color(Color::Named(NamedColor::BrightWhite), &theme, true);
        assert_eq!(indexed, named);
    }

    #[test]
    fn indexed_196_bright_red_cube() {
        // 196 - 16 = 180; r=180/36=5, g=(180/6)%6=0, b=180%6=0
        // r=5 -> 55+5*40=255, g=0 -> 0, b=0 -> 0
        let theme = test_theme();
        let result = resolve_color(Color::Indexed(196), &theme, true);
        assert_eq!(result, [255, 0, 0]);
    }

    #[test]
    fn indexed_232_darkest_gray() {
        // 232: val = 8 + (232-232)*10 = 8
        let theme = test_theme();
        let result = resolve_color(Color::Indexed(232), &theme, true);
        assert_eq!(result, [8, 8, 8]);
    }

    #[test]
    fn indexed_255_lightest_gray() {
        // 255: val = 8 + (255-232)*10 = 8 + 230 = 238
        let theme = test_theme();
        let result = resolve_color(Color::Indexed(255), &theme, true);
        assert_eq!(result, [238, 238, 238]);
    }

    #[test]
    fn indexed_16_cube_origin() {
        // 16-16=0; r=0, g=0, b=0 -> all 0
        let theme = test_theme();
        let result = resolve_color(Color::Indexed(16), &theme, true);
        assert_eq!(result, [0, 0, 0]);
    }

    #[test]
    fn indexed_231_cube_max() {
        // 231-16=215; r=215/36=5, g=(215/6)%6=5, b=215%6=5
        // all -> 55+5*40=255
        let theme = test_theme();
        let result = resolve_color(Color::Indexed(231), &theme, true);
        assert_eq!(result, [255, 255, 255]);
    }

    #[test]
    fn spec_direct_passthrough() {
        let theme = test_theme();
        let result = resolve_color(
            Color::Spec(Rgb {
                r: 0xAB,
                g: 0xCD,
                b: 0xEF,
            }),
            &theme,
            true,
        );
        assert_eq!(result, [0xAB, 0xCD, 0xEF]);
    }

    #[test]
    fn index_to_rgb_cube_green() {
        // Index 46: 46-16=30; r=30/36=0, g=(30/6)%6=5, b=30%6=0
        // r=0, g=55+5*40=255, b=0
        let result = index_to_rgb(46);
        assert_eq!(result, [0, 255, 0]);
    }

    #[test]
    fn index_to_rgb_cube_blue() {
        // Index 21: 21-16=5; r=0, g=0, b=5 -> 55+5*40=255
        let result = index_to_rgb(21);
        assert_eq!(result, [0, 0, 255]);
    }

    #[test]
    fn index_to_rgb_grayscale_mid() {
        // Index 244: val = 8 + (244-232)*10 = 8 + 120 = 128
        let result = index_to_rgb(244);
        assert_eq!(result, [128, 128, 128]);
    }
}

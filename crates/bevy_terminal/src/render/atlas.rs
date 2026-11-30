use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, Weight,
};

/// Key identifying a glyph variant in the atlas.
#[derive(Hash, Eq, PartialEq, Clone, Copy, Debug)]
pub struct GlyphKey {
    pub character: char,
    pub bold: bool,
    pub italic: bool,
    pub is_wide: bool,
}

/// Location of a glyph within the atlas grid.
#[derive(Clone, Copy, Debug)]
pub struct GlyphAtlasEntry {
    pub atlas_x: u16,
    pub atlas_y: u16,
    pub is_wide: bool,
}

/// Font metrics derived from the monospace font.
#[derive(Clone, Copy, Debug)]
pub struct FontMetrics {
    pub cell_width: f32,
    pub cell_height: f32,
    pub baseline_offset: f32,
}

/// A texture atlas of rasterized glyphs for terminal rendering.
#[derive(Resource)]
pub struct GlyphAtlas {
    pub image_handle: Handle<Image>,
    pub font_system: FontSystem,
    pub swash_cache: SwashCache,
    pub metrics: FontMetrics,
    pub glyph_map: HashMap<GlyphKey, GlyphAtlasEntry>,
    pub atlas_cols: u32,
    pub atlas_rows: u32,
    pub next_slot: (u32, u32),
    pub font_size: f32,
    cell_pixel_width: u32,
    cell_pixel_height: u32,
}

impl GlyphAtlas {
    /// Create a new glyph atlas, pre-rendering common terminal characters.
    /// Attempts to load bundled JetBrains Mono fonts from the assets directory.
    pub fn new(images: &mut Assets<Image>, font_size: f32) -> Self {
        let mut font_system = FontSystem::new();
        let swash_cache = SwashCache::new();

        // Load bundled JetBrains Mono font variants when the default_font feature is enabled.
        // Uses include_bytes! to embed fonts in the binary for crates.io compatibility.
        #[cfg(feature = "default_font")]
        {
            let fonts: &[(&str, &[u8])] = &[
                ("JetBrainsMono-Regular.ttf", include_bytes!("../../fonts/JetBrainsMono-Regular.ttf")),
                ("JetBrainsMono-Bold.ttf", include_bytes!("../../fonts/JetBrainsMono-Bold.ttf")),
                ("JetBrainsMono-Italic.ttf", include_bytes!("../../fonts/JetBrainsMono-Italic.ttf")),
                ("JetBrainsMono-BoldItalic.ttf", include_bytes!("../../fonts/JetBrainsMono-BoldItalic.ttf")),
            ];
            for (name, data) in fonts {
                font_system.db_mut().load_font_data(data.to_vec());
                log::info!("Loaded bundled font: {}", name);
            }
        }
        #[cfg(not(feature = "default_font"))]
        log::info!("default_font feature disabled; using system fonts only");

        // Measure cell dimensions using a reference character
        let (cell_width, cell_height, baseline_offset) = measure_cell(&mut font_system, font_size);

        let cell_pixel_width = cell_width.ceil() as u32;
        let cell_pixel_height = cell_height.ceil() as u32;

        // Estimate glyph count: ASCII printable (95) + box-drawing (128) + block elements (32) = 255
        // Need room for bold/italic variants requested on demand
        let estimated_glyphs: u32 = 1024;
        let atlas_cols = (estimated_glyphs as f32).sqrt().ceil() as u32;
        let atlas_rows = estimated_glyphs.div_ceil(atlas_cols);

        let atlas_pixel_width = atlas_cols * cell_pixel_width;
        let atlas_pixel_height = atlas_rows * cell_pixel_height;

        // Create the atlas image filled with transparent black
        let data = vec![0u8; (atlas_pixel_width * atlas_pixel_height * 4) as usize];
        let mut image = Image::new(
            Extent3d {
                width: atlas_pixel_width,
                height: atlas_pixel_height,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::all(),
        );
        // Nearest filtering avoids sampling across tightly packed atlas cells,
        // which otherwise bleeds neighbouring glyphs into cell edges.
        image.sampler = ImageSampler::nearest();

        let image_handle = images.add(image);

        let metrics = FontMetrics {
            cell_width,
            cell_height,
            baseline_offset,
        };

        let mut atlas = GlyphAtlas {
            image_handle: image_handle.clone(),
            font_system,
            swash_cache,
            metrics,
            glyph_map: HashMap::new(),
            atlas_cols,
            atlas_rows,
            next_slot: (0, 0),
            font_size,
            cell_pixel_width,
            cell_pixel_height,
        };

        // Collect all characters to pre-render
        let mut chars_to_render: Vec<char> = Vec::with_capacity(300);

        // ASCII printable: 0x20..=0x7E
        for c in 0x20u8..=0x7E {
            chars_to_render.push(c as char);
        }

        // Box-drawing: U+2500..=U+257F
        for c in 0x2500u32..=0x257F {
            if let Some(ch) = char::from_u32(c) {
                chars_to_render.push(ch);
            }
        }

        // Block elements: U+2580..=U+259F
        for c in 0x2580u32..=0x259F {
            if let Some(ch) = char::from_u32(c) {
                chars_to_render.push(ch);
            }
        }

        // Pre-render all initial glyphs (regular variant only for Phase 1)
        let Some(mut image) = images.get_mut(&image_handle) else {
            log::error!("Failed to retrieve atlas image immediately after creation");
            return atlas;
        };
        for ch in chars_to_render {
            let key = GlyphKey {
                character: ch,
                bold: false,
                italic: false,
                is_wide: false,
            };
            atlas.rasterize_glyph(key, font_size, &mut image);
        }

        atlas
    }

    /// Look up or rasterize a glyph on demand.
    /// When `wide` is true, the glyph will be rasterized into a 2-cell-wide atlas slot.
    /// Returns `None` if the atlas is full and the glyph hasn't been cached.
    pub fn get_or_rasterize(
        &mut self,
        character: char,
        bold: bool,
        italic: bool,
        wide: bool,
        font_size: f32,
        images: &mut Assets<Image>,
    ) -> Option<GlyphAtlasEntry> {
        let key = GlyphKey {
            character,
            bold,
            italic,
            is_wide: wide,
        };

        if let Some(entry) = self.glyph_map.get(&key) {
            return Some(*entry);
        }

        // Scope the asset borrow so `images` can be borrowed again for growth.
        {
            let mut image = images.get_mut(&self.image_handle)?;
            if let Some(entry) = self.rasterize_glyph(key, font_size, &mut image) {
                return Some(entry);
            }
        }

        // Atlas may be full -- try growing it and retrying
        if self.grow_atlas(images) {
            let mut image = images.get_mut(&self.image_handle)?;
            if let Some(entry) = self.rasterize_glyph(key, font_size, &mut image) {
                return Some(entry);
            }
        }

        // Fall back to the regular (non-bold, non-italic) variant.
        if bold || italic {
            let fallback_key = GlyphKey {
                character,
                bold: false,
                italic: false,
                is_wide: wide,
            };
            return self.glyph_map.get(&fallback_key).copied();
        }

        None
    }

    /// Allocate the next slot(s) in the atlas grid.
    /// `slot_width` is 1 for normal glyphs, 2 for wide characters.
    /// Returns `None` if the atlas is full.
    fn allocate_slot(&mut self, slot_width: u32) -> Option<(u32, u32)> {
        let (col, row) = self.next_slot;
        if row >= self.atlas_rows {
            log::warn!(
                "Glyph atlas full ({} x {} slots), will attempt to grow",
                self.atlas_cols,
                self.atlas_rows
            );
            return None;
        }

        // For wide slots, if there's not enough room on this row, wrap to next row.
        let (col, row) = if col + slot_width > self.atlas_cols {
            (0, row + 1)
        } else {
            (col, row)
        };

        if row >= self.atlas_rows {
            log::error!(
                "Glyph atlas is full ({} x {} slots). Cannot allocate more glyphs.",
                self.atlas_cols,
                self.atlas_rows
            );
            return None;
        }

        let slot = (col, row);

        // Advance past all consumed columns
        let next_col = col + slot_width;
        if next_col >= self.atlas_cols {
            self.next_slot = (0, row + 1);
        } else {
            self.next_slot = (next_col, row);
        }

        Some(slot)
    }

    /// Rasterize a single glyph and place it into the atlas.
    fn rasterize_glyph(
        &mut self,
        key: GlyphKey,
        font_size: f32,
        image: &mut Image,
    ) -> Option<GlyphAtlasEntry> {
        let slot_width = if key.is_wide { 2u32 } else { 1u32 };
        let slot = self.allocate_slot(slot_width)?;

        let entry = GlyphAtlasEntry {
            atlas_x: slot.0 as u16,
            atlas_y: slot.1 as u16,
            is_wide: key.is_wide,
        };

        // Space gets an empty slot
        if key.character == ' ' {
            self.glyph_map.insert(key, entry);
            return Some(entry);
        }

        // Create a buffer with the single character
        let line_height = font_size * 1.2;
        let metrics = Metrics::new(font_size, line_height);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);

        let mut attrs = Attrs::new().family(Family::Name("JetBrains Mono"));
        if key.bold {
            attrs = attrs.weight(Weight::BOLD);
        }
        if key.italic {
            attrs = attrs.style(Style::Italic);
        }

        let text: String = key.character.to_string();
        buffer.set_text(
            &mut self.font_system,
            &text,
            &attrs,
            Shaping::Advanced,
            None,
        );

        // For wide glyphs, allow the buffer width to span 2 cells
        let buffer_pixel_width = self.cell_pixel_width as f32 * slot_width as f32 * 2.0;
        buffer.set_size(
            &mut self.font_system,
            Some(buffer_pixel_width),
            Some(self.cell_pixel_height as f32 * 2.0),
        );
        buffer.shape_until_scroll(&mut self.font_system, true);

        // The blit region spans slot_width cells horizontally
        let blit_cell_w = self.cell_pixel_width * slot_width;

        // Rasterize via layout runs
        let mut rendered = false;
        for run in buffer.layout_runs() {
            for glyph in run.glyphs.iter() {
                let physical = glyph.physical((0., run.line_y), 1.0);

                let glyph_image = self
                    .swash_cache
                    .get_image_uncached(&mut self.font_system, physical.cache_key);

                if let Some(glyph_img) = glyph_image {
                    blit_glyph_to_atlas(
                        &glyph_img,
                        physical.x,
                        physical.y,
                        image,
                        &BlitParams {
                            slot_col: slot.0,
                            slot_row: slot.1,
                            cell_w: blit_cell_w,
                            cell_h: self.cell_pixel_height,
                            base_cell_w: self.cell_pixel_width,
                        },
                    );
                    rendered = true;
                }
            }
        }

        if !rendered && key.character != ' ' {
            log::warn!(
                "Failed to rasterize glyph U+{:04X} '{}', mapping to empty slot",
                key.character as u32,
                key.character
            );
        }

        self.glyph_map.insert(key, entry);
        Some(entry)
    }

    /// Grow the atlas by doubling the number of rows, mutating the image in-place.
    /// This preserves the existing image handle so all materials remain valid.
    fn grow_atlas(&mut self, images: &mut Assets<Image>) -> bool {
        let old_rows = self.atlas_rows;
        let new_rows = old_rows * 2;
        let atlas_pixel_width = self.atlas_cols * self.cell_pixel_width;
        let new_pixel_height = new_rows * self.cell_pixel_height;

        log::warn!(
            "Glyph atlas full, growing from {} to {} rows ({} x {} pixels)",
            old_rows,
            new_rows,
            atlas_pixel_width,
            new_pixel_height
        );

        let Some(mut image) = images.get_mut(&self.image_handle) else {
            return false;
        };

        // Resize the image data in-place, extending with zeroes.
        let new_size = (atlas_pixel_width * new_pixel_height * 4) as usize;
        if let Some(data) = image.data.as_mut() {
            data.resize(new_size, 0);
        } else {
            return false;
        }

        // Update the texture descriptor to match the new dimensions.
        image.texture_descriptor.size = Extent3d {
            width: atlas_pixel_width,
            height: new_pixel_height,
            depth_or_array_layers: 1,
        };

        self.atlas_rows = new_rows;
        true
    }
}

/// Measure the cell dimensions of the monospace font at the given size.
fn measure_cell(font_system: &mut FontSystem, font_size: f32) -> (f32, f32, f32) {
    let line_height = font_size * 1.2;
    let metrics = Metrics::new(font_size, line_height);
    let mut buffer = Buffer::new(font_system, metrics);

    let attrs = Attrs::new().family(Family::Name("JetBrains Mono"));
    buffer.set_text(font_system, "M", &attrs, Shaping::Advanced, None);
    buffer.set_size(font_system, Some(200.0), Some(200.0));
    buffer.shape_until_scroll(font_system, true);

    let mut cell_width: f32 = font_size * 0.6; // fallback
    let mut baseline_y: f32 = 0.0;

    for run in buffer.layout_runs() {
        baseline_y = run.line_y;
        for glyph in run.glyphs.iter() {
            if glyph.w > 0.0 {
                cell_width = glyph.w;
                break;
            }
        }
    }

    (cell_width, line_height, baseline_y)
}

/// Parameters for blitting a glyph into the atlas.
struct BlitParams {
    slot_col: u32,
    slot_row: u32,
    /// Total width of the blit region (cell_pixel_width * slot_width).
    cell_w: u32,
    cell_h: u32,
    /// Base cell width (single cell), used to compute the pixel origin.
    base_cell_w: u32,
}

/// Blit a rasterized swash glyph image into the atlas at the given grid slot.
fn blit_glyph_to_atlas(
    glyph_img: &cosmic_text::SwashImage,
    glyph_x: i32,
    glyph_y: i32,
    atlas_image: &mut Image,
    params: &BlitParams,
) {
    let BlitParams {
        slot_col,
        slot_row,
        cell_w,
        cell_h,
        base_cell_w,
    } = *params;
    let atlas_data = match atlas_image.data.as_mut() {
        Some(data) => data,
        None => return,
    };
    let atlas_width = atlas_image.texture_descriptor.size.width;

    let placement = &glyph_img.placement;
    let img_w = placement.width as i32;
    let img_h = placement.height as i32;

    // The pixel origin uses base_cell_w for column addressing (slot_col is in base-cell units)
    let origin_x = (slot_col * base_cell_w) as i32 + glyph_x + placement.left;
    let origin_y = (slot_row * cell_h) as i32 + glyph_y - placement.top;

    let slot_x_min = (slot_col * base_cell_w) as i32;
    let slot_y_min = (slot_row * cell_h) as i32;
    let slot_x_max = slot_x_min + cell_w as i32;
    let slot_y_max = slot_y_min + cell_h as i32;

    match glyph_img.content {
        SwashContent::Mask => {
            for py in 0..img_h {
                for px in 0..img_w {
                    let ax = origin_x + px;
                    let ay = origin_y + py;

                    if ax < slot_x_min || ax >= slot_x_max || ay < slot_y_min || ay >= slot_y_max {
                        continue;
                    }

                    let src_idx = (py * img_w + px) as usize;
                    if src_idx >= glyph_img.data.len() {
                        continue;
                    }
                    let alpha = glyph_img.data[src_idx];

                    let dst_idx = ((ay as u32 * atlas_width + ax as u32) * 4) as usize;
                    if dst_idx + 3 < atlas_data.len() {
                        // White glyph with alpha
                        atlas_data[dst_idx] = 255;
                        atlas_data[dst_idx + 1] = 255;
                        atlas_data[dst_idx + 2] = 255;
                        atlas_data[dst_idx + 3] = alpha;
                    }
                }
            }
        }
        SwashContent::Color => {
            for py in 0..img_h {
                for px in 0..img_w {
                    let ax = origin_x + px;
                    let ay = origin_y + py;

                    if ax < slot_x_min || ax >= slot_x_max || ay < slot_y_min || ay >= slot_y_max {
                        continue;
                    }

                    let src_idx = ((py * img_w + px) * 4) as usize;
                    if src_idx + 3 >= glyph_img.data.len() {
                        continue;
                    }

                    let dst_idx = ((ay as u32 * atlas_width + ax as u32) * 4) as usize;
                    if dst_idx + 3 < atlas_data.len() {
                        atlas_data[dst_idx] = glyph_img.data[src_idx];
                        atlas_data[dst_idx + 1] = glyph_img.data[src_idx + 1];
                        atlas_data[dst_idx + 2] = glyph_img.data[src_idx + 2];
                        atlas_data[dst_idx + 3] = glyph_img.data[src_idx + 3];
                    }
                }
            }
        }
        SwashContent::SubpixelMask => {
            log::warn!("SubpixelMask glyph content not supported, skipping");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measure_cell_reasonable_metrics_at_14pt() {
        let mut font_system = FontSystem::new();
        let (cell_width, cell_height, baseline_offset) = measure_cell(&mut font_system, 14.0);

        // Acceptance: cell_width ~8-10px at 14pt
        assert!(
            cell_width >= 5.0 && cell_width <= 15.0,
            "cell_width {cell_width} out of expected range 5-15px at 14pt"
        );
        assert!(
            cell_height > 0.0 && cell_height <= 30.0,
            "cell_height {cell_height} out of expected range 0-30px"
        );
        assert!(
            baseline_offset >= 0.0,
            "baseline_offset {baseline_offset} should be non-negative"
        );
    }

    #[test]
    fn allocate_slot_fills_grid() {
        let mut atlas = GlyphAtlas {
            image_handle: Handle::default(),
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            metrics: FontMetrics {
                cell_width: 8.0,
                cell_height: 16.0,
                baseline_offset: 12.0,
            },
            glyph_map: HashMap::new(),
            atlas_cols: 2,
            atlas_rows: 2,
            next_slot: (0, 0),
            font_size: 14.0,
            cell_pixel_width: 8,
            cell_pixel_height: 16,
        };

        assert_eq!(atlas.allocate_slot(1), Some((0, 0)));
        assert_eq!(atlas.allocate_slot(1), Some((1, 0)));
        assert_eq!(atlas.allocate_slot(1), Some((0, 1)));
        assert_eq!(atlas.allocate_slot(1), Some((1, 1)));
        assert_eq!(atlas.allocate_slot(1), None); // full
    }

    #[test]
    fn allocate_wide_slot_wraps_row() {
        let mut atlas = GlyphAtlas {
            image_handle: Handle::default(),
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            metrics: FontMetrics {
                cell_width: 8.0,
                cell_height: 16.0,
                baseline_offset: 12.0,
            },
            glyph_map: HashMap::new(),
            atlas_cols: 3,
            atlas_rows: 3,
            next_slot: (0, 0),
            font_size: 14.0,
            cell_pixel_width: 8,
            cell_pixel_height: 16,
        };

        // Allocate a single-width slot at (0,0)
        assert_eq!(atlas.allocate_slot(1), Some((0, 0)));
        // Now at (1,0). A wide slot needs 2 cols, but only 2 remain (cols 1,2) -- fits.
        assert_eq!(atlas.allocate_slot(2), Some((1, 0)));
        // Now at (0,1) after wrapping. Allocate single at (0,1).
        assert_eq!(atlas.allocate_slot(1), Some((0, 1)));
        // Now at (1,1). Single at (1,1).
        assert_eq!(atlas.allocate_slot(1), Some((1, 1)));
        // Now at (2,1). Wide needs 2 cols but only 1 remains -- wraps to (0,2).
        assert_eq!(atlas.allocate_slot(2), Some((0, 2)));
        // Now at (2,2). Only 1 col remains, single fits.
        assert_eq!(atlas.allocate_slot(1), Some((2, 2)));
        // Full now.
        assert_eq!(atlas.allocate_slot(1), None);
    }
}

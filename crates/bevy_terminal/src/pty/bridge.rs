use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::TermDamage;
use bevy::prelude::*;

use crate::components::*;
use crate::events::TerminalEvent;
use crate::render::atlas::GlyphAtlas;
use crate::render::cell_buffer::PackedCell;

use super::TerminalInstances;

/// System that polls all backend event channels and converts
/// [`alacritty_terminal::event::Event`] values into [`TerminalEvent`] messages.
/// Also inserts [`TerminalDirty`] on wakeup and [`TerminalExited`] on child exit.
pub fn drain_terminal_events_system(
    query: Query<(Entity, &TerminalBackendId), Without<TerminalExited>>,
    instances: Res<TerminalInstances>,
    mut event_writer: MessageWriter<TerminalEvent>,
    mut commands: Commands,
) {
    // Build a lookup from backend_id -> entity (only for entities not already exited).
    let id_to_entity: std::collections::HashMap<u64, Entity> =
        query.iter().map(|(e, bid)| (bid.0, e)).collect();

    for (&backend_id, backend) in instances.iter() {
        loop {
            match backend.event_rx.try_recv() {
                Ok(event) => match event {
                    alacritty_terminal::event::Event::Title(title) => {
                        event_writer.write(TerminalEvent::TitleChanged { backend_id, title });
                    }
                    alacritty_terminal::event::Event::Bell => {
                        event_writer.write(TerminalEvent::Bell { backend_id });
                    }
                    alacritty_terminal::event::Event::ChildExit(code) => {
                        event_writer.write(TerminalEvent::ChildExited {
                            backend_id,
                            status: Some(code),
                        });
                        if let Some(&entity) = id_to_entity.get(&backend_id) {
                            commands
                                .entity(entity)
                                .insert(TerminalExited { status: Some(code) });
                        }
                    }
                    alacritty_terminal::event::Event::Exit => {
                        event_writer.write(TerminalEvent::ChildExited {
                            backend_id,
                            status: None,
                        });
                        if let Some(&entity) = id_to_entity.get(&backend_id) {
                            commands
                                .entity(entity)
                                .insert(TerminalExited { status: None });
                        }
                    }
                    alacritty_terminal::event::Event::Wakeup => {
                        event_writer.write(TerminalEvent::Wakeup { backend_id });
                        if let Some(&entity) = id_to_entity.get(&backend_id) {
                            commands.entity(entity).insert(TerminalDirty);
                        }
                    }
                    alacritty_terminal::event::Event::ClipboardStore(_ty, text) => {
                        event_writer.write(TerminalEvent::ClipboardStore { backend_id, text });
                    }
                    alacritty_terminal::event::Event::ClipboardLoad(_ty, _) => {
                        event_writer.write(TerminalEvent::ClipboardLoad { backend_id });
                    }
                    // PtyWrite: terminal wants to send data back to the PTY
                    // (e.g., device status responses like cursor position reports).
                    alacritty_terminal::event::Event::PtyWrite(data) => {
                        if let Err(e) = backend.sender.send(alacritty_terminal::event_loop::Msg::Input(data.into_bytes().into())) {
                            log::debug!("Failed to send PtyWrite response: {e}");
                        }
                    }
                    // Events we don't forward to Bevy.
                    alacritty_terminal::event::Event::MouseCursorDirty
                    | alacritty_terminal::event::Event::ResetTitle
                    | alacritty_terminal::event::Event::ColorRequest(_, _)
                    | alacritty_terminal::event::Event::TextAreaSizeRequest(_)
                    | alacritty_terminal::event::Event::CursorBlinkingChange => {}
                },
                Err(crossbeam_channel::TryRecvError::Empty) => break,
                Err(crossbeam_channel::TryRecvError::Disconnected) => {
                    if backend.alive {
                        log::warn!("Terminal backend {} event channel disconnected", backend_id);
                        if let Some(&entity) = id_to_entity.get(&backend_id) {
                            commands.entity(entity).insert(TerminalExited { status: None });
                        }
                    }
                    break;
                }
            }
        }
    }
}

/// System that locks each dirty terminal once per frame, extracts cell data into
/// [`TerminalCellData`], rasterizes any new glyphs, and removes the [`TerminalDirty`]
/// marker. Uses `try_lock_unfair` to avoid blocking the render loop.
#[allow(clippy::drop_non_drop)] // Intentional: drops RenderableContent to release borrow on term
pub fn extract_terminal_state_system(
    mut query: Query<(Entity, &TerminalBackendId, &mut TerminalCellData, &TerminalThemeData), With<TerminalDirty>>,
    instances: Res<TerminalInstances>,
    atlas: Option<ResMut<GlyphAtlas>>,
    images: Option<ResMut<Assets<Image>>>,
    mut commands: Commands,
) {
    let (Some(mut atlas), Some(mut images)) = (atlas, images) else {
        return;
    };
    let font_size = atlas.font_size;

    for (entity, backend_id, mut cell_data, theme) in query.iter_mut() {
        let Some(backend) = instances.get(backend_id.0) else {
            continue;
        };

        // Try to lock without blocking; skip this frame if contended.
        let Some(mut term) = backend.term.try_lock_unfair() else {
            log::debug!("Lock contention: skipped terminal {}", backend_id.0);
            continue;
        };

        let num_cols = term.columns();
        let num_lines = term.screen_lines();
        let total_cells = num_cols * num_lines;

        // Check damage to determine what needs updating.
        let damage = term.damage();
        let needs_full_rebuild = cell_data.cells.len() != total_cells;

        // Collect damaged line info before dropping the mutable borrow.
        let damaged_lines: Option<Vec<(usize, usize, usize)>> = if needs_full_rebuild {
            None // Full rebuild needed regardless
        } else {
            match damage {
                TermDamage::Full => None, // Full rebuild
                TermDamage::Partial(iter) => {
                    let lines: Vec<(usize, usize, usize)> = iter
                        .map(|bounds| (bounds.line, bounds.left, bounds.right))
                        .collect();
                    Some(lines)
                }
            }
        };

        // Reset damage tracking now.
        term.reset_damage();

        /// Extract cursor metadata from a RenderableContent's cursor.
        fn extract_cursor(cursor: &alacritty_terminal::term::RenderableCursor) -> (i32, i32, u32) {
            let col = cursor.point.column.0 as i32;
            let row = cursor.point.line.0;
            let style = match cursor.shape {
                alacritty_terminal::vte::ansi::CursorShape::Block => 1u32,
                alacritty_terminal::vte::ansi::CursorShape::Beam => 2,
                alacritty_terminal::vte::ansi::CursorShape::Underline => 3,
                alacritty_terminal::vte::ansi::CursorShape::HollowBlock => 4,
                alacritty_terminal::vte::ansi::CursorShape::Hidden => 0,
            };
            (col, row, style)
        }

        match damaged_lines {
            None => {
                // Full rebuild: iterate all cells via renderable_content (single call).
                let content = term.renderable_content();
                let (cursor_col, cursor_row, cursor_style) = extract_cursor(&content.cursor);
                let selection = content.selection;
                let mut cells = vec![PackedCell::default(); total_cells];

                for indexed in content.display_iter {
                    let line = indexed.point.line.0;
                    let col = indexed.point.column.0;

                    if line < 0 || line as usize >= num_lines {
                        continue;
                    }
                    if col >= num_cols {
                        continue;
                    }

                    let idx = line as usize * num_cols + col;
                    let mut packed = pack_cell(
                        indexed.cell,
                        &mut atlas,
                        &mut images,
                        font_size,
                        theme,
                    );
                    if let Some(ref sel) = selection
                        && sel.contains(indexed.point) {
                            packed.flags |= crate::render::cell_buffer::FLAG_SELECTED as u32;
                        }
                    cells[idx] = packed;
                }

                drop(term);
                // Fix up WIDE_SPACER atlas coords: point to the right half of the wide glyph.
                fixup_wide_spacer_atlas(&mut cells, num_cols);
                cell_data.cells = cells;
                cell_data.cursor_col = cursor_col;
                cell_data.cursor_row = cursor_row;
                cell_data.cursor_style = cursor_style;
            }
            Some(lines) => {
                // For partial/no-damage paths, get cursor info from renderable_content.
                let content = term.renderable_content();
                let (cursor_col, cursor_row, cursor_style) = extract_cursor(&content.cursor);
                let selection = content.selection;
                drop(content);

                if lines.is_empty() {
                    // No damage at all - just update cursor and selection.
                    // Selection may change without damage (mouse drag), so always recheck.
                    if selection.is_some() || cell_data.cells.iter().any(|c| c.flags & crate::render::cell_buffer::FLAG_SELECTED as u32 != 0) {
                        // Clear/set selection flags on existing cells.
                        for row in 0..num_lines {
                            for col in 0..num_cols {
                                let idx = row * num_cols + col;
                                let point = Point::new(Line(row as i32), Column(col));
                                let is_selected = selection.as_ref().is_some_and(|s| s.contains(point));
                                if is_selected {
                                    cell_data.cells[idx].flags |= crate::render::cell_buffer::FLAG_SELECTED as u32;
                                } else {
                                    cell_data.cells[idx].flags &= !(crate::render::cell_buffer::FLAG_SELECTED as u32);
                                }
                            }
                        }
                    }
                } else {
                    // Partial update: only repack damaged lines by accessing the grid directly.
                    let grid = term.grid();
                    let display_offset = grid.display_offset();

                    for (viewport_line, left, right) in &lines {
                        let grid_line = Line(*viewport_line as i32 - display_offset as i32);
                        let row_start = *viewport_line * num_cols;
                        let col_start = (*left).min(num_cols);
                        let col_end = (*right + 1).min(num_cols);

                        for col in col_start..col_end {
                            let cell = &grid[grid_line][Column(col)];
                            let idx = row_start + col;
                            let mut packed = pack_cell(
                                cell,
                                &mut atlas,
                                &mut images,
                                font_size,
                                theme,
                            );
                            let point = Point::new(Line(*viewport_line as i32), Column(col));
                            if let Some(ref sel) = selection
                                && sel.contains(point) {
                                    packed.flags |= crate::render::cell_buffer::FLAG_SELECTED as u32;
                                }
                            cell_data.cells[idx] = packed;
                        }
                    }

                    // Fix up WIDE_SPACER atlas coords for damaged lines.
                    fixup_wide_spacer_atlas(&mut cell_data.cells, num_cols);
                }
                drop(term);
                cell_data.cursor_col = cursor_col;
                cell_data.cursor_row = cursor_row;
                cell_data.cursor_style = cursor_style;
            }
        }

        commands.entity(entity).remove::<TerminalDirty>();
    }
}

/// Pack a single terminal cell into a `PackedCell` for GPU consumption.
fn pack_cell(
    cell: &alacritty_terminal::term::cell::Cell,
    atlas: &mut GlyphAtlas,
    images: &mut Assets<Image>,
    font_size: f32,
    theme: &TerminalThemeData,
) -> PackedCell {
    let cell_flags = cell.flags;
    let is_bold = cell_flags.contains(Flags::BOLD);
    let is_italic = cell_flags.contains(Flags::ITALIC);

    let mut flags: u16 = 0;
    if is_bold {
        flags |= crate::render::cell_buffer::FLAG_BOLD;
    }
    if is_italic {
        flags |= crate::render::cell_buffer::FLAG_ITALIC;
    }
    // Map underline styles to style bits (bits 10-12).
    {
        use crate::render::cell_buffer::*;
        let style = if cell_flags.contains(Flags::DASHED_UNDERLINE) {
            UNDERLINE_STYLE_DASHED
        } else if cell_flags.contains(Flags::DOTTED_UNDERLINE) {
            UNDERLINE_STYLE_DOTTED
        } else if cell_flags.contains(Flags::UNDERCURL) {
            UNDERLINE_STYLE_CURLY
        } else if cell_flags.contains(Flags::DOUBLE_UNDERLINE) {
            UNDERLINE_STYLE_DOUBLE
        } else if cell_flags.contains(Flags::UNDERLINE) {
            UNDERLINE_STYLE_SINGLE
        } else {
            UNDERLINE_STYLE_NONE
        };
        if style != UNDERLINE_STYLE_NONE {
            flags |= FLAG_UNDERLINE;
            flags |= style << FLAG_UNDERLINE_STYLE_SHIFT;
        }
    }
    if cell_flags.contains(Flags::STRIKEOUT) {
        flags |= crate::render::cell_buffer::FLAG_STRIKETHROUGH;
    }
    if cell_flags.contains(Flags::DIM) {
        flags |= crate::render::cell_buffer::FLAG_DIM;
    }
    if cell_flags.contains(Flags::INVERSE) {
        flags |= crate::render::cell_buffer::FLAG_INVERSE;
    }
    if cell_flags.contains(Flags::HIDDEN) {
        flags |= crate::render::cell_buffer::FLAG_HIDDEN;
    }
    if cell_flags.contains(Flags::WIDE_CHAR) {
        flags |= crate::render::cell_buffer::FLAG_WIDE_CHAR;
    }
    if cell_flags.contains(Flags::WIDE_CHAR_SPACER) {
        flags |= crate::render::cell_buffer::FLAG_WIDE_SPACER;
    }

    let ch = cell.c;
    let is_wide = cell_flags.contains(Flags::WIDE_CHAR);
    let (atlas_x, atlas_y) = atlas
        .get_or_rasterize(ch, is_bold, is_italic, is_wide, font_size, images)
        .map(|e| (e.atlas_x, e.atlas_y))
        .unwrap_or((0, 0));

    let fg_rgb = crate::render::color::resolve_color(cell.fg, &theme.0, true);
    let bg_rgb = crate::render::color::resolve_color(cell.bg, &theme.0, false);
    let fg = [fg_rgb[0], fg_rgb[1], fg_rgb[2], 0xFF];
    let bg = [bg_rgb[0], bg_rgb[1], bg_rgb[2], 0xFF];

    PackedCell::new(atlas_x, atlas_y, flags, fg, bg)
}

/// Fix up WIDE_SPACER cells: set their atlas coords to point at the right half
/// of the wide character glyph (the atlas cell to the right of the WIDE_CHAR cell).
fn fixup_wide_spacer_atlas(cells: &mut [PackedCell], num_cols: usize) {
    for idx in 1..cells.len() {
        let col = idx % num_cols;
        if col == 0 {
            continue; // First column can't be a spacer from a left neighbor
        }
        if cells[idx].flags & crate::render::cell_buffer::FLAG_WIDE_SPACER as u32 != 0 {
            let left = &cells[idx - 1];
            let left_atlas_x = left.atlas_x();
            let left_atlas_y = left.atlas_y();
            // Point to the next atlas cell (right half of the 2-cell-wide glyph).
            cells[idx].glyph = ((left_atlas_x + 1) as u32) | ((left_atlas_y as u32) << 16);
        }
    }
}

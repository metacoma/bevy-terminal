use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use bevy::prelude::*;

use crate::components::*;
use crate::events::TerminalEvent;
use crate::render::atlas::GlyphAtlas;
use crate::render::cell_buffer::PackedCell;

use super::TerminalInstances;

pub fn drain_terminal_events_system(
    query: Query<(Entity, &TerminalBackendId), Without<TerminalExited>>,
    instances: Res<TerminalInstances>,
    mut event_writer: MessageWriter<TerminalEvent>,
    mut commands: Commands,
) {
    // Build a lookup from backend_id -> entity (only for entities not already exited).
    let id_to_entity: std::collections::HashMap<u64, Entity> = query
        .iter()
        .map(|(e, bid)| (bid.0, e))
        .collect();

    for (&backend_id, backend) in instances.iter() {
        while let Ok(event) = backend.event_rx.try_recv() {
            match event {
                alacritty_terminal::event::Event::Title(title) => {
                    event_writer.write(TerminalEvent::TitleChanged {
                        backend_id,
                        title,
                    });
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
                        commands.entity(entity).insert(TerminalExited {
                            status: Some(code),
                        });
                    }
                }
                alacritty_terminal::event::Event::Exit => {
                    event_writer.write(TerminalEvent::ChildExited {
                        backend_id,
                        status: None,
                    });
                    if let Some(&entity) = id_to_entity.get(&backend_id) {
                        commands.entity(entity).insert(TerminalExited {
                            status: None,
                        });
                    }
                }
                alacritty_terminal::event::Event::Wakeup => {
                    event_writer.write(TerminalEvent::Wakeup { backend_id });
                    if let Some(&entity) = id_to_entity.get(&backend_id) {
                        commands.entity(entity).insert(TerminalDirty);
                    }
                }
                alacritty_terminal::event::Event::ClipboardStore(_ty, text) => {
                    event_writer.write(TerminalEvent::ClipboardStore {
                        backend_id,
                        text,
                    });
                }
                alacritty_terminal::event::Event::ClipboardLoad(_ty, _) => {
                    event_writer.write(TerminalEvent::ClipboardLoad { backend_id });
                }
                // Events we don't forward to Bevy.
                alacritty_terminal::event::Event::MouseCursorDirty
                | alacritty_terminal::event::Event::ResetTitle
                | alacritty_terminal::event::Event::ColorRequest(_, _)
                | alacritty_terminal::event::Event::PtyWrite(_)
                | alacritty_terminal::event::Event::TextAreaSizeRequest(_)
                | alacritty_terminal::event::Event::CursorBlinkingChange => {}
            }
        }
    }
}

pub fn extract_terminal_state_system(
    mut query: Query<(Entity, &TerminalBackendId, &mut TerminalCellData, &TerminalThemeData), With<TerminalDirty>>,
    instances: Res<TerminalInstances>,
    mut atlas: ResMut<GlyphAtlas>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let font_size = 14.0; // TODO: get from config

    for (entity, backend_id, mut cell_data, theme) in query.iter_mut() {
        let Some(backend) = instances.get(backend_id.0) else {
            continue;
        };

        // Try to lock without blocking; skip this frame if contended.
        let Some(term) = backend.term.try_lock_unfair() else {
            continue;
        };

        let content = term.renderable_content();
        let num_cols = term.columns();
        let num_lines = term.screen_lines();
        let total_cells = num_cols * num_lines;

        // Pre-fill with empty cells.
        let mut cells = vec![PackedCell::default(); total_cells];

        let cursor = content.cursor;

        for indexed in content.display_iter {
            let line = indexed.point.line.0;
            let col = indexed.point.column.0;

            // Only process visible cells (line 0..num_lines).
            if line < 0 || line as usize >= num_lines {
                continue;
            }
            if col >= num_cols {
                continue;
            }

            let idx = line as usize * num_cols + col;

            // Map cell flags to our PackedCell flags.
            let mut flags: u16 = 0;
            let cell_flags = indexed.cell.flags;
            let is_bold = cell_flags.contains(Flags::BOLD);
            let is_italic = cell_flags.contains(Flags::ITALIC);
            if is_bold {
                flags |= crate::render::cell_buffer::FLAG_BOLD;
            }
            if is_italic {
                flags |= crate::render::cell_buffer::FLAG_ITALIC;
            }
            if cell_flags.contains(Flags::UNDERLINE) {
                flags |= crate::render::cell_buffer::FLAG_UNDERLINE;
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

            // Get the character and look up its atlas coordinates.
            let ch = indexed.cell.c;
            let (atlas_x, atlas_y) = atlas
                .get_or_rasterize(ch, is_bold, is_italic, font_size, &mut images)
                .map(|e| (e.atlas_x, e.atlas_y))
                .unwrap_or((0, 0));

            let fg_rgb = crate::render::color::resolve_color(indexed.cell.fg, &theme.0, true);
            let bg_rgb = crate::render::color::resolve_color(indexed.cell.bg, &theme.0, false);
            let fg = [fg_rgb[0], fg_rgb[1], fg_rgb[2], 0xFF];
            let bg = [bg_rgb[0], bg_rgb[1], bg_rgb[2], 0xFF];

            cells[idx] = PackedCell::new(atlas_x, atlas_y, flags, fg, bg);
        }

        // Drop lock before mutating ECS.
        let cursor_col = cursor.point.column.0 as i32;
        let cursor_row = cursor.point.line.0;
        // Map alacritty CursorShape to our shader convention:
        // shader: 0=hidden, 1=block, 2=bar, 3=underline
        // alacritty: Block=0, Underline=1, Beam=2, HollowBlock=3, Hidden=4
        let cursor_style = match cursor.shape {
            alacritty_terminal::vte::ansi::CursorShape::Block => 1u32,
            alacritty_terminal::vte::ansi::CursorShape::Underline => 3,
            alacritty_terminal::vte::ansi::CursorShape::Beam => 2,
            alacritty_terminal::vte::ansi::CursorShape::HollowBlock => 1, // render as block for now
            alacritty_terminal::vte::ansi::CursorShape::Hidden => 0,
        };
        drop(term);

        cell_data.cells = cells;
        cell_data.cursor_col = cursor_col;
        cell_data.cursor_row = cursor_row;
        cell_data.cursor_style = cursor_style;

        commands.entity(entity).remove::<TerminalDirty>();
    }
}

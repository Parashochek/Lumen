use crate::terminal::{GridPos, Selection, TerminalTab};
use crate::theme::{brighten_ansi, resolve_color, CursorStyle, Theme};
use egui::{pos2, vec2, Align2, Color32, FontFamily, FontId, Rect, Sense, Stroke, StrokeKind, Ui};

pub struct TerminalMetrics {
    pub cell_w: f32,
    pub cell_h: f32,
    pub font_id: FontId,
}

impl TerminalMetrics {
    pub fn compute(ctx: &egui::Context, font_size: f32) -> Self {
        let font_id = FontId::new(font_size, FontFamily::Monospace);
        let cell_w = ctx.fonts(|f| {
            let w = f.layout_no_wrap("M".to_string(), font_id.clone(), Color32::WHITE).size().x;
            w.max(font_size * 0.55)
        });
        let cell_h = (font_size * 1.32).ceil();
        Self {
            cell_w,
            cell_h,
            font_id,
        }
    }
}

pub enum ContextAction {
    None,
    Copy,
    Paste,
    SelectAll,
    Clear,
    NewTab,
    Restart,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    CycleCursor,
}

pub struct RenderOutput {
    pub context_action: ContextAction,
    pub clicked: bool,
    pub scroll_delta_lines: i32,
    pub scroll_grid_pos: Option<GridPos>,
}

pub fn render_terminal(
    ui: &mut Ui,
    tab: &mut TerminalTab,
    theme: &Theme,
    font_size: f32,
    cursor_style: CursorStyle,
    window_focused: bool,
) -> RenderOutput {
    let mut output = RenderOutput {
        context_action: ContextAction::None,
        clicked: false,
        scroll_delta_lines: 0,
        scroll_grid_pos: None,
    };

    let avail = ui.available_size();
    let pad_x = 12.0;
    let pad_y = 8.0;
    let scrollbar_w = 10.0;

    let metrics = TerminalMetrics::compute(ui.ctx(), font_size);
    let inner_w = (avail.x - pad_x * 2.0 - scrollbar_w).max(metrics.cell_w * 10.0);
    let inner_h = (avail.y - pad_y * 2.0).max(metrics.cell_h * 2.0);

    let cols = (inner_w / metrics.cell_w).floor().max(10.0).min(400.0) as u16;
    let rows = (inner_h / metrics.cell_h).floor().max(2.0).min(200.0) as u16;
    tab.resize(rows, cols);

    let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    // Background fill
    painter.rect_filled(rect, 0.0, theme.bg);

    let grid_origin = pos2(rect.left() + pad_x, rect.top() + pad_y);

    // Pointer -> grid coordinate helper
    let to_grid = |pos: egui::Pos2| -> GridPos {
        let rel_x = (pos.x - grid_origin.x).max(0.0);
        let rel_y = (pos.y - grid_origin.y).max(0.0);
        let col = (rel_x / metrics.cell_w).floor().min((cols.saturating_sub(1)) as f32) as u16;
        let row = (rel_y / metrics.cell_h).floor().min((rows.saturating_sub(1)) as f32) as u16;
        GridPos { row, col }
    };

    // Mouse selection
    if response.clicked() {
        output.clicked = true;
    }
    if response.double_clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            tab.select_word_at(to_grid(pos));
            tab.is_selecting = false;
        }
    } else if response.triple_clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            tab.select_line_at(to_grid(pos).row);
            tab.is_selecting = false;
        }
    } else if response.drag_started_by(egui::PointerButton::Primary) {
        if let Some(pos) = response.interact_pointer_pos() {
            let gp = to_grid(pos);
            tab.selection = Some(Selection {
                anchor: gp,
                cursor: gp,
            });
            tab.is_selecting = true;
        }
    } else if response.dragged_by(egui::PointerButton::Primary) && tab.is_selecting {
        if let Some(pos) = response.interact_pointer_pos() {
            let gp = to_grid(pos);
            if let Some(ref mut sel) = tab.selection {
                sel.cursor = gp;
            }
        }
    } else if response.drag_stopped() {
        tab.is_selecting = false;
        if let Some(sel) = tab.selection {
            if sel.is_single_empty() {
                tab.selection = None;
            }
        }
    } else if response.clicked_by(egui::PointerButton::Primary) {
        tab.selection = None;
    }

    // Remember URL under pointer when opening context menu
    let ctx_url_id = ui.make_persistent_id("terminal_context_url");
    if response.secondary_clicked() {
        let found = response.interact_pointer_pos().and_then(|pos| {
            tab.url_at(to_grid(pos)).map(|(u, _, _)| u)
        });
        ui.memory_mut(|m| {
            if let Some(u) = found {
                m.data.insert_temp(ctx_url_id, u);
            } else {
                m.data.remove::<String>(ctx_url_id);
            }
        });
    }

    // Set cursor icon & handle Ctrl+Click URLs
    let mods = ui.input(|i| i.modifiers);
    let hovered_url = if response.hovered() && mods.ctrl {
        response.hover_pos().and_then(|pos| {
            let gp = to_grid(pos);
            tab.url_at(gp).map(|(url, c0, c1)| (url, gp.row, c0, c1))
        })
    } else {
        None
    };

    if let Some((ref url, _, _, _)) = hovered_url {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if response.clicked_by(egui::PointerButton::Primary) {
            tab.selection = None;
            let _ = std::process::Command::new("explorer.exe").arg(url).spawn();
        }
    } else if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }

    // Scroll wheel (only when Ctrl is NOT held — Ctrl+wheel zooms font).
    // Uses pointer containment + raw_scroll_delta (reliable for discrete Windows wheel notches
    // AND smooth trackpads), with accumulator for fractional deltas.
    let pointer_pos = ui.input(|i| i.pointer.hover_pos().or(i.pointer.latest_pos()));
    let pointer_in_term = pointer_pos.map_or(false, |p| rect.contains(p));
    if (response.hovered() || pointer_in_term) && !mods.ctrl {
        let (raw_y, smooth_y, event_scroll_y) = ui.input(|i| {
            let ev_y: f32 = i
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::MouseWheel { unit, delta, .. } => Some(match unit {
                        egui::MouseWheelUnit::Line => delta.y * 3.0,
                        egui::MouseWheelUnit::Page => delta.y * rows as f32,
                        egui::MouseWheelUnit::Point => delta.y / metrics.cell_h.max(12.0),
                    }),
                    _ => None,
                })
                .sum();
            (i.raw_scroll_delta.y, i.smooth_scroll_delta.y, ev_y)
        });

        let scroll_lines = if event_scroll_y.abs() > 0.01 {
            let acc_id = ui.make_persistent_id("term_scroll_acc");
            let prev_acc: f32 = ui.memory(|m| m.data.get_temp(acc_id)).unwrap_or(0.0);
            let total = prev_acc + event_scroll_y;
            let whole = total.trunc() as i32;
            ui.memory_mut(|m| m.data.insert_temp(acc_id, total - whole as f32));
            whole
        } else {
            let fallback = if raw_y.abs() >= 1.0 { raw_y } else { smooth_y };
            if fallback.abs() >= 1.0 {
                let l = (fallback / 20.0).round() as i32;
                if l == 0 {
                    if fallback > 0.0 { 3 } else { -3 }
                } else {
                    l
                }
            } else {
                0
            }
        };

        if scroll_lines != 0 {
            output.scroll_delta_lines = scroll_lines;
            output.scroll_grid_pos = pointer_pos.map(to_grid);
        }
    }

    // Draw terminal grid
    if let Ok(parser) = tab.parser.lock() {
        let screen = parser.screen();
        let (screen_rows, screen_cols) = screen.size();
        let cursor_pos = screen.cursor_position();
        let hide_cursor = screen.hide_cursor() || tab.scroll_offset > 0 || tab.is_exited();
        let selection = tab.selection;

        // Pass 1: Cell backgrounds (merged into horizontal runs per row for crispness & speed)
        for row in 0..screen_rows {
            let y = grid_origin.y + row as f32 * metrics.cell_h;
            let mut run_start_col = 0u16;
            let mut run_color: Option<Color32> = None;

            for col in 0..screen_cols {
                let mut cell_bg = theme.bg;
                if let Some(cell) = screen.cell(row, col) {
                    let fg_raw = cell.fgcolor();
                    let bg_raw = cell.bgcolor();
                    cell_bg = if cell.inverse() {
                        resolve_color(fg_raw, true, theme)
                    } else {
                        resolve_color(bg_raw, false, theme)
                    };
                }
                if selection.map_or(false, |s| s.contains(row, col)) {
                    cell_bg = theme.selection_bg;
                }

                let draw_color = if cell_bg != theme.bg { Some(cell_bg) } else { None };
                if draw_color != run_color {
                    if let Some(c) = run_color {
                        let x0 = grid_origin.x + run_start_col as f32 * metrics.cell_w;
                        let x1 = grid_origin.x + col as f32 * metrics.cell_w;
                        painter.rect_filled(
                            Rect::from_min_max(pos2(x0, y), pos2(x1 + 0.5, y + metrics.cell_h + 0.5)),
                            0.0,
                            c,
                        );
                    }
                    run_color = draw_color;
                    run_start_col = col;
                }
            }
            if let Some(c) = run_color {
                let x0 = grid_origin.x + run_start_col as f32 * metrics.cell_w;
                let x1 = grid_origin.x + screen_cols as f32 * metrics.cell_w;
                painter.rect_filled(
                    Rect::from_min_max(pos2(x0, y), pos2(x1 + 0.5, y + metrics.cell_h + 0.5)),
                    0.0,
                    c,
                );
            }
        }

        // Pass 2: Cursor (under glyph for block style)
        let blink_on = if tab.cursor_should_be_solid() || !window_focused {
            true
        } else {
            let t = ui.input(|i| i.time);
            (t * 2.0) as u64 % 2 == 0
        };

        let mut cursor_cell_rect: Option<Rect> = None;
        if !hide_cursor && cursor_pos.0 < screen_rows && cursor_pos.1 < screen_cols {
            let cx = grid_origin.x + cursor_pos.1 as f32 * metrics.cell_w;
            let cy = grid_origin.y + cursor_pos.0 as f32 * metrics.cell_h;
            let cell_rect = Rect::from_min_size(pos2(cx, cy), vec2(metrics.cell_w, metrics.cell_h));
            cursor_cell_rect = Some(cell_rect);

            if !window_focused {
                painter.rect_stroke(
                    cell_rect.shrink(0.5),
                    1.0,
                    Stroke::new(1.2_f32, theme.cursor.gamma_multiply(0.75)),
                    StrokeKind::Inside,
                );
            } else if blink_on {
                match cursor_style {
                    CursorStyle::Block => {
                        painter.rect_filled(cell_rect, 1.5, theme.cursor);
                    }
                    CursorStyle::Bar => {
                        let bar = Rect::from_min_size(pos2(cx, cy + 1.0), vec2(2.2, metrics.cell_h - 2.0));
                        painter.rect_filled(bar, 1.0, theme.cursor);
                    }
                    CursorStyle::Underline => {
                        let ul = Rect::from_min_size(
                            pos2(cx, cy + metrics.cell_h - 2.5),
                            vec2(metrics.cell_w, 2.2),
                        );
                        painter.rect_filled(ul, 1.0, theme.cursor);
                    }
                }
            }

            // Keep cursor blinking alive smoothly
            if window_focused && !tab.cursor_should_be_solid() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(260));
            }
        }

        // Pass 3: Text glyphs & underlines
        for row in 0..screen_rows {
            let y = grid_origin.y + row as f32 * metrics.cell_h;
            let mut col = 0u16;
            while col < screen_cols {
                let Some(cell) = screen.cell(row, col) else {
                    col += 1;
                    continue;
                };
                if cell.is_wide_continuation() {
                    col += 1;
                    continue;
                }

                let contents = cell.contents();
                let is_wide = cell.is_wide();
                let span_cols = if is_wide { 2.0 } else { 1.0 };

                let mut fg = if cell.inverse() {
                    resolve_color(cell.bgcolor(), false, theme)
                } else {
                    match cell.fgcolor() {
                        vt100::Color::Idx(i) if cell.bold() && i < 8 => brighten_ansi(i, theme),
                        other => resolve_color(other, true, theme),
                    }
                };

                // Invert glyph color inside solid block cursor for crisp readability
                let on_block_cursor = window_focused
                    && blink_on
                    && cursor_style == CursorStyle::Block
                    && cursor_cell_rect.is_some()
                    && row == cursor_pos.0
                    && col == cursor_pos.1;
                if on_block_cursor {
                    fg = theme.bg;
                }

                let x = grid_origin.x + col as f32 * metrics.cell_w;

                if !contents.is_empty() && contents != " " {
                    if !draw_box_drawing_glyph(&painter, &contents, x, y, metrics.cell_w, metrics.cell_h, fg) {
                        painter.text(
                            pos2(x, y + metrics.cell_h * 0.5),
                            Align2::LEFT_CENTER,
                            &contents,
                            metrics.font_id.clone(),
                            fg,
                        );
                        // Faux-bold subtle overstrike for bold glyphs (monospace crispness)
                        if cell.bold() && !on_block_cursor {
                            painter.text(
                                pos2(x + 0.55, y + metrics.cell_h * 0.5),
                                Align2::LEFT_CENTER,
                                &contents,
                                metrics.font_id.clone(),
                                fg,
                            );
                        }
                    }
                }

                if cell.underline() {
                    let ul_y = y + metrics.cell_h - 2.0;
                    painter.line_segment(
                        [pos2(x, ul_y), pos2(x + metrics.cell_w * span_cols, ul_y)],
                        Stroke::new(1.0_f32, fg),
                    );
                }

                col += if is_wide { 2 } else { 1 };
            }
        }
    }

    // Highlight hovered URL when holding Ctrl
    if let Some((_, urow, c0, c1)) = hovered_url {
        let y = grid_origin.y + (urow as f32 + 1.0) * metrics.cell_h - 1.5;
        let x0 = grid_origin.x + c0 as f32 * metrics.cell_w;
        let x1 = grid_origin.x + (c1 as f32 + 1.0) * metrics.cell_w;
        painter.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(1.5_f32, theme.accent));
    }

    // Minimalist interactive scrollbar on right edge
    let max_sb = tab.max_scrollback_available();
    if max_sb > 0 {
        let track_rect = Rect::from_min_max(
            pos2(rect.right() - scrollbar_w, rect.top() + 4.0),
            pos2(rect.right() - 1.0, rect.bottom() - 4.0),
        );
        let total = (max_sb + rows as usize) as f32;
        let thumb_ratio = (rows as f32 / total).clamp(0.06, 1.0);
        let thumb_h = (track_rect.height() * thumb_ratio).max(24.0);
        let scrollable_h = (track_rect.height() - thumb_h).max(1.0);
        let pos_ratio = 1.0 - (tab.scroll_offset as f32 / max_sb as f32).clamp(0.0, 1.0);
        let thumb_y = track_rect.top() + pos_ratio * scrollable_h;
        let thumb_rect = Rect::from_min_size(pos2(track_rect.left() + 2.0, thumb_y), vec2(5.5, thumb_h));

        let sb_resp = ui.interact(track_rect, ui.make_persistent_id("term_scrollbar"), Sense::click_and_drag());
        if sb_resp.clicked() || sb_resp.dragged() {
            if let Some(p) = sb_resp.interact_pointer_pos() {
                let ratio = ((p.y - track_rect.top() - thumb_h * 0.5) / scrollable_h).clamp(0.0, 1.0);
                let new_offset = ((1.0 - ratio) * max_sb as f32).round() as usize;
                tab.set_scroll_offset(new_offset);
                tab.selection = None;
            }
        }

        let thumb_color = if sb_resp.dragged() || tab.scroll_offset > 0 {
            theme.accent.gamma_multiply(0.85)
        } else if sb_resp.hovered() {
            theme.accent.gamma_multiply(0.55)
        } else {
            theme.border.gamma_multiply(0.75)
        };
        painter.rect_filled(thumb_rect, 3.0, thumb_color);
    }

    // Exit / Error banner overlay
    if tab.is_exited() {
        let banner_h = 46.0;
        let banner_rect = Rect::from_center_size(
            pos2(rect.center().x, rect.bottom() - banner_h * 0.5 - 14.0),
            vec2((rect.width() - 48.0).min(540.0), banner_h),
        );
        painter.rect_filled(banner_rect, 10.0, theme.surface_popup.gamma_multiply(0.96));
        painter.rect_stroke(
            banner_rect,
            10.0,
            Stroke::new(1.0_f32, theme.accent.gamma_multiply(0.7)),
            StrokeKind::Inside,
        );
        let msg = if let Some(ref err) = tab.error_message {
            err.clone()
        } else if let Some(ref st) = *tab.exit_status_text.lock().unwrap() {
            format!("Процесс завершён ({st}).  Enter — перезапустить  •  Ctrl+Shift+W — закрыть")
        } else {
            "Процесс завершён.  Enter — перезапустить  •  Ctrl+Shift+W — закрыть".to_string()
        };
        painter.text(
            banner_rect.center(),
            Align2::CENTER_CENTER,
            msg,
            FontId::new(13.0, FontFamily::Proportional),
            theme.text_primary,
        );
    }

    // Right-click context menu
    response.context_menu(|ui| {
        ui.set_min_width(210.0);
        let ctx_url: Option<String> = ui.memory(|m| m.data.get_temp(ctx_url_id));
        if let Some(ref url) = ctx_url {
            if ui.button("Открыть ссылку в браузере").clicked() {
                let _ = std::process::Command::new("explorer.exe").arg(url).spawn();
                ui.close_menu();
            }
            ui.separator();
        }
        let has_sel = tab.selection.map_or(false, |s| !s.is_single_empty());
        if ui
            .add_enabled(has_sel, egui::Button::new("Копировать        Ctrl+Shift+C"))
            .clicked()
        {
            output.context_action = ContextAction::Copy;
            ui.close_menu();
        }
        if ui.button("Вставить          Ctrl+Shift+V").clicked() {
            output.context_action = ContextAction::Paste;
            ui.close_menu();
        }
        if ui.button("Выделить экран").clicked() {
            output.context_action = ContextAction::SelectAll;
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Новая вкладка     Ctrl+Shift+T").clicked() {
            output.context_action = ContextAction::NewTab;
            ui.close_menu();
        }
        if ui.button("Очистить          Ctrl+Shift+K").clicked() {
            output.context_action = ContextAction::Clear;
            ui.close_menu();
        }
        if tab.is_exited() && ui.button("Перезапустить     Enter").clicked() {
            output.context_action = ContextAction::Restart;
            ui.close_menu();
        }
        ui.separator();
        if ui.button(format!("Курсор: {}", cursor_style.label())).clicked() {
            output.context_action = ContextAction::CycleCursor;
            ui.close_menu();
        }
        if ui.button("Увеличить шрифт   Ctrl +").clicked() {
            output.context_action = ContextAction::ZoomIn;
            ui.close_menu();
        }
        if ui.button("Уменьшить шрифт   Ctrl -").clicked() {
            output.context_action = ContextAction::ZoomOut;
            ui.close_menu();
        }
        if ui.button("Сбросить шрифт    Ctrl 0").clicked() {
            output.context_action = ContextAction::ZoomReset;
            ui.close_menu();
        }
    });

    output
}

/// Renders crisp, seamless vector box-drawing characters (no missing glyphs or hairline gaps).
fn draw_box_drawing_glyph(
    painter: &egui::Painter,
    s: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: Color32,
) -> bool {
    let mut chars = s.chars();
    let (Some(ch), None) = (chars.next(), chars.next()) else {
        return false;
    };
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let left = pos2(x, cy);
    let right = pos2(x + w + 0.5, cy);
    let top = pos2(cx, y);
    let bottom = pos2(cx, y + h + 0.5);
    let center = pos2(cx, cy);
    let thin = Stroke::new(1.1_f32, color);
    let thick = Stroke::new(2.2_f32, color);

    match ch {
        '─' => { painter.line_segment([left, right], thin); }
        '━' => { painter.line_segment([left, right], thick); }
        '│' => { painter.line_segment([top, bottom], thin); }
        '┃' => { painter.line_segment([top, bottom], thick); }
        '┌' | '╭' => {
            painter.line_segment([center, right], thin);
            painter.line_segment([center, bottom], thin);
        }
        '┐' | '╮' => {
            painter.line_segment([left, center], thin);
            painter.line_segment([center, bottom], thin);
        }
        '└' | '╰' => {
            painter.line_segment([top, center], thin);
            painter.line_segment([center, right], thin);
        }
        '┘' | '╯' => {
            painter.line_segment([top, center], thin);
            painter.line_segment([left, center], thin);
        }
        '├' => {
            painter.line_segment([top, bottom], thin);
            painter.line_segment([center, right], thin);
        }
        '┤' => {
            painter.line_segment([top, bottom], thin);
            painter.line_segment([left, center], thin);
        }
        '┬' => {
            painter.line_segment([left, right], thin);
            painter.line_segment([center, bottom], thin);
        }
        '┴' => {
            painter.line_segment([left, right], thin);
            painter.line_segment([top, center], thin);
        }
        '┼' => {
            painter.line_segment([left, right], thin);
            painter.line_segment([top, bottom], thin);
        }
        _ => return false,
    }
    true
}

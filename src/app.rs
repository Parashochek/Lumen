use crate::input::encode_key;
use crate::renderer::{render_terminal, ContextAction};
use crate::shell::{detect_shells, ShellProfile};
use crate::terminal::{GridPos, Selection, TerminalTab};
use crate::theme::{CursorStyle, Theme, THEMES};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, Event, FontFamily, FontId, Key, Layout,
    Rect, ResizeDirection, Sense, Stroke, StrokeKind, ViewportCommand,
};

fn quote_path(path: &str) -> String {
    if path.contains([' ', '\t', '&', '(', ')', '\'', '{', '}']) {
        format!("\"{path}\"")
    } else {
        path.to_string()
    }
}

fn temp_image_path(prefix: &str, ext: &str) -> std::path::PathBuf {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("{prefix}_{ts}.{ext}"))
}

fn save_arboard_image_to_temp(img: &arboard::ImageData<'_>) -> Option<String> {
    let path = temp_image_path("lumen_clip", "png");
    let w = u32::try_from(img.width).ok()?;
    let h = u32::try_from(img.height).ok()?;
    image::save_buffer_with_format(
        &path,
        &img.bytes,
        w,
        h,
        image::ExtendedColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .ok()?;
    Some(path.to_string_lossy().into_owned())
}

#[cfg(target_os = "windows")]
extern "system" {
    fn GetAsyncKeyState(v_key: i32) -> i16;
}

#[cfg(target_os = "windows")]
fn is_vk_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

const DEFAULT_FONT_SIZE: f32 = 14.5;
const MIN_FONT_SIZE: f32 = 10.0;
const MAX_FONT_SIZE: f32 = 28.0;

pub struct LumenApp {
    shells: Vec<ShellProfile>,
    tabs: Vec<TerminalTab>,
    active_tab: usize,
    next_tab_id: u64,
    theme_idx: usize,
    cursor_style: CursorStyle,
    font_size: f32,
    show_status_bar: bool,
    renaming_tab: Option<(u64, String)>,
    clipboard: Option<arboard::Clipboard>,
    should_exit: bool,
    status_toast: Option<(String, std::time::Instant)>,
    show_shortcuts: bool,
    initial_cwd: Option<String>,
    prev_vk_v_down: bool,
    app_icon: Option<egui::TextureHandle>,
}

impl LumenApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_cwd: Option<String>,
        launch_override: Option<(String, Vec<String>, Option<String>)>,
    ) -> Self {
        let shells = detect_shells();
        let default_shell = shells[0].clone();
        let (override_cmd, custom_title) = match launch_override {
            Some((prog, args, title)) => (Some((prog, args)), title),
            None => (None, None),
        };
        let mut first_tab = TerminalTab::new_with_override(
            1,
            default_shell,
            32,
            110,
            initial_cwd.clone(),
            override_cmd,
            cc.egui_ctx.clone(),
        );
        first_tab.custom_title = custom_title;

        let app_icon = image::load_from_memory(crate::APP_ICON_PNG).ok().map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            cc.egui_ctx.load_texture("app_icon", color_image, egui::TextureOptions::LINEAR)
        });

        let app = Self {
            shells,
            tabs: vec![first_tab],
            active_tab: 0,
            next_tab_id: 2,
            theme_idx: 0,
            cursor_style: CursorStyle::Block,
            font_size: DEFAULT_FONT_SIZE,
            show_status_bar: true,
            renaming_tab: None,
            clipboard: arboard::Clipboard::new().ok(),
            should_exit: false,
            status_toast: None,
            show_shortcuts: false,
            initial_cwd,
            prev_vk_v_down: false,
            app_icon,
        };
        app.apply_egui_visuals(&cc.egui_ctx);
        app
    }

    fn theme(&self) -> &'static Theme {
        &THEMES[self.theme_idx % THEMES.len()]
    }

    fn apply_egui_visuals(&self, ctx: &egui::Context) {
        let t = self.theme();
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = t.bg_chrome;
        visuals.window_fill = t.surface_popup;
        visuals.window_stroke = Stroke::new(1.0_f32, t.border);
        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.menu_corner_radius = CornerRadius::same(8);
        visuals.popup_shadow = egui::epaint::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(120),
        };
        visuals.widgets.noninteractive.bg_fill = t.bg_chrome;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
        visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
        visuals.widgets.hovered.bg_fill = t.bg_tab_hover;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
        visuals.widgets.active.bg_fill = t.accent.gamma_multiply(0.25);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
        visuals.selection.bg_fill = t.accent.gamma_multiply(0.35);
        ctx.set_visuals(visuals);
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), std::time::Instant::now()));
    }

    fn new_tab(&mut self, profile: ShellProfile, ctx: &egui::Context) {
        let (rows, cols) = self
            .tabs
            .get(self.active_tab)
            .map(|t| (t.rows, t.cols))
            .unwrap_or((32, 110));
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let tab = TerminalTab::new(id, profile, rows, cols, self.initial_cwd.clone(), ctx.clone());
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
    }

    fn close_tab(&mut self, idx: usize) {
        if self.tabs.len() <= 1 {
            self.should_exit = true;
            return;
        }
        if idx < self.tabs.len() {
            let removed_id = self.tabs[idx].id;
            if self.renaming_tab.as_ref().map(|(id, _)| *id) == Some(removed_id) {
                self.renaming_tab = None;
            }
            self.tabs.remove(idx);
            if self.active_tab >= self.tabs.len() {
                self.active_tab = self.tabs.len() - 1;
            } else if idx < self.active_tab {
                self.active_tab -= 1;
            }
        }
    }

    fn copy_selection(&mut self, ctx: &egui::Context) {
        if let Some(text) = self.tabs.get(self.active_tab).and_then(|t| t.selected_text()) {
            ctx.copy_text(text.clone());
            if let Some(ref mut cb) = self.clipboard {
                let _ = cb.set_text(text);
            }
            self.set_toast("Скопировано");
        }
    }

    fn paste_clipboard(&mut self) -> bool {
        // 1. Plain text from clipboard
        let text = self
            .clipboard
            .as_mut()
            .and_then(|cb| cb.get_text().ok())
            .filter(|s| !s.is_empty());
        if let Some(txt) = text {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.paste_text(&txt);
                return true;
            }
            return false;
        }
        // 2. Copied files / images from Explorer or Telegram (CF_HDROP / FileDrop)
        let files = self
            .clipboard
            .as_mut()
            .and_then(|cb| cb.get().file_list().ok())
            .filter(|v| !v.is_empty());
        if let Some(file_list) = files {
            let parts: Vec<String> = file_list
                .into_iter()
                .map(|p| quote_path(&p.to_string_lossy()))
                .collect();
            let joined = parts.join(" ");
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.paste_text(&joined);
            }
            self.set_toast(if parts.len() == 1 {
                "Файл вставлен".to_string()
            } else {
                format!("Файлов вставлено: {}", parts.len())
            });
            return true;
        }
        // 3. Raw bitmap / PNG image (e.g. Win+Shift+S / PrintScreen / Copy Image)
        let img_path = self
            .clipboard
            .as_mut()
            .and_then(|cb| cb.get_image().ok())
            .and_then(|img| save_arboard_image_to_temp(&img));
        if let Some(path) = img_path {
            let quoted = quote_path(&path);
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.paste_text(&quoted);
            }
            self.set_toast("Картинка вставлена");
            return true;
        }
        false
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }

        let mut parts = Vec::new();
        for file in dropped {
            if let Some(path) = file.path {
                parts.push(quote_path(&path.to_string_lossy()));
            } else if let Some(bytes) = file.bytes {
                let name = if file.name.trim().is_empty() {
                    "lumen_drop.png".to_string()
                } else {
                    file.name.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_")
                };
                let target = temp_image_path("lumen_drop", &name);
                if std::fs::write(&target, &*bytes).is_ok() {
                    parts.push(quote_path(&target.to_string_lossy()));
                }
            }
        }

        if !parts.is_empty() {
            let joined = parts.join(" ");
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.paste_text(&joined);
            }
            self.set_toast(if parts.len() == 1 {
                "Файл вставлен".to_string()
            } else {
                format!("Файлов вставлено: {}", parts.len())
            });
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
    }

    fn zoom(&mut self, delta: f32) {
        let new_size = (self.font_size + delta).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        if (new_size - self.font_size).abs() > 0.01 {
            self.font_size = new_size;
            self.set_toast(format!("Шрифт {:.0}px", self.font_size));
        }
    }

    fn handle_keyboard(&mut self, ctx: &egui::Context) {
        // Don't steal keystrokes while renaming a tab inline
        if self.renaming_tab.is_some() {
            #[cfg(target_os = "windows")]
            {
                self.prev_vk_v_down = is_vk_down(0x56);
            }
            return;
        }

        let events = ctx.input(|i| i.events.clone());
        let mods_global = ctx.input(|i| i.modifiers);

        // Ctrl + Mouse wheel font zoom
        let zoom_wheel = ctx.input(|i| {
            if i.modifiers.ctrl {
                i.smooth_scroll_delta.y
            } else {
                0.0
            }
        });
        if zoom_wheel.abs() > 4.0 {
            self.zoom(if zoom_wheel > 0.0 { 1.0 } else { -1.0 });
        }

        let mut close_idx: Option<usize> = None;
        let mut new_shell: Option<ShellProfile> = None;
        let mut pasted_this_frame = false;
        let mut copied_this_frame = false;

        for event in events {
            match event {
                Event::Copy => {
                    if !copied_this_frame {
                        self.copy_selection(ctx);
                        copied_this_frame = true;
                    }
                }
                Event::Paste(text) => {
                    if !pasted_this_frame {
                        if !text.is_empty() {
                            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                                tab.paste_text(&text);
                            }
                            pasted_this_frame = true;
                        } else if self.paste_clipboard() {
                            pasted_this_frame = true;
                        }
                    }
                }
                Event::Text(text) => {
                    // Ignore control characters that arrive alongside Ctrl shortcuts
                    if !mods_global.ctrl && !mods_global.command {
                        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                            if mods_global.alt {
                                let mut buf = vec![0x1b];
                                buf.extend_from_slice(text.as_bytes());
                                tab.write_bytes(&buf);
                            } else {
                                tab.write_bytes(text.as_bytes());
                            }
                        }
                    }
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    // Window fullscreen toggle
                    if key == Key::F11 {
                        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                        continue;
                    }

                    // Tab management shortcuts
                    if modifiers.ctrl && modifiers.shift && key == Key::T {
                        new_shell = Some(self.shells[0].clone());
                        continue;
                    }
                    if modifiers.ctrl && modifiers.shift && key == Key::W {
                        close_idx = Some(self.active_tab);
                        continue;
                    }
                    if modifiers.ctrl && (key == Key::Tab || key == Key::PageDown) && !modifiers.shift {
                        if !self.tabs.is_empty() {
                            self.active_tab = (self.active_tab + 1) % self.tabs.len();
                        }
                        continue;
                    }
                    if modifiers.ctrl
                        && ((modifiers.shift && key == Key::Tab) || key == Key::PageUp)
                    {
                        if !self.tabs.is_empty() {
                            self.active_tab = (self.active_tab + self.tabs.len() - 1) % self.tabs.len();
                        }
                        continue;
                    }

                    // Ctrl+1..9 direct tab switching
                    if modifiers.ctrl && !modifiers.shift && !modifiers.alt {
                        let num = match key {
                            Key::Num1 => Some(0),
                            Key::Num2 => Some(1),
                            Key::Num3 => Some(2),
                            Key::Num4 => Some(3),
                            Key::Num5 => Some(4),
                            Key::Num6 => Some(5),
                            Key::Num7 => Some(6),
                            Key::Num8 => Some(7),
                            Key::Num9 => Some(8),
                            _ => None,
                        };
                        if let Some(i) = num {
                            if i < self.tabs.len() {
                                self.active_tab = i;
                                continue;
                            }
                        }
                    }

                    // Copy / Paste / Clear
                    if modifiers.ctrl && modifiers.shift && key == Key::C {
                        if !copied_this_frame {
                            self.copy_selection(ctx);
                            copied_this_frame = true;
                        }
                        continue;
                    }
                    if (modifiers.ctrl && modifiers.shift && key == Key::V)
                        || (modifiers.shift && key == Key::Insert)
                        || (modifiers.ctrl && !modifiers.shift && !modifiers.alt && key == Key::V)
                    {
                        if !pasted_this_frame {
                            self.paste_clipboard();
                            pasted_this_frame = true;
                        }
                        continue;
                    }
                    if modifiers.ctrl && modifiers.shift && key == Key::K {
                        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                            tab.clear_screen();
                        }
                        continue;
                    }

                    // Smart Ctrl+C: copy if selection active, else send SIGINT
                    if modifiers.ctrl && !modifiers.shift && !modifiers.alt && key == Key::C {
                        let has_sel = self
                            .tabs
                            .get(self.active_tab)
                            .and_then(|t| t.selection)
                            .map_or(false, |s| !s.is_single_empty());
                        if has_sel {
                            self.copy_selection(ctx);
                            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                                tab.selection = None;
                            }
                            continue;
                        }
                    }

                    // Font zoom
                    if modifiers.ctrl && (key == Key::Equals || key == Key::Plus) {
                        self.zoom(1.0);
                        continue;
                    }
                    if modifiers.ctrl && key == Key::Minus {
                        self.zoom(-1.0);
                        continue;
                    }
                    if modifiers.ctrl && key == Key::Num0 {
                        self.font_size = DEFAULT_FONT_SIZE;
                        self.set_toast(format!("Шрифт {:.0}px", self.font_size));
                        continue;
                    }

                    // Shift+PageUp / Shift+PageDown scrollback
                    if modifiers.shift && key == Key::PageUp {
                        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                            let h = tab.rows.saturating_sub(2) as i32;
                            tab.scroll_by(h);
                        }
                        continue;
                    }
                    if modifiers.shift && key == Key::PageDown {
                        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                            let h = tab.rows.saturating_sub(2) as i32;
                            tab.scroll_by(-h);
                        }
                        continue;
                    }

                    // If tab process exited, Enter restarts it
                    if key == Key::Enter {
                        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                            if tab.is_exited() {
                                tab.spawn_shell();
                                continue;
                            }
                        }
                    }

                    // Forward encoded key to PTY
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let app_cursor = tab.application_cursor();
                        if let Some(bytes) = encode_key(key, modifiers, app_cursor) {
                            tab.write_bytes(&bytes);
                        }
                    }
                }
                _ => {}
            }
        }

        if let Some(profile) = new_shell {
            self.new_tab(profile, ctx);
        }
        if let Some(idx) = close_idx {
            self.close_tab(idx);
        }

        // Workaround for egui-winit 0.31 swallowing Ctrl+V when the clipboard contains
        // non-text data (images, screenshots, or CF_HDROP copied files).
        // Also works identically on both EN (V) and RU (М) layouts via physical VK_V.
        #[cfg(target_os = "windows")]
        {
            let focused = ctx.input(|i| i.focused);
            let v_down = is_vk_down(0x56); // VK_V
            let ctrl_down = is_vk_down(0x11) || mods_global.ctrl; // VK_CONTROL
            let alt_down = is_vk_down(0x12) || mods_global.alt; // VK_MENU
            if focused && ctrl_down && !alt_down && v_down && !self.prev_vk_v_down && !pasted_this_frame {
                self.paste_clipboard();
            }
            self.prev_vk_v_down = v_down;
        }
    }

    fn draw_titlebar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let t = self.theme().clone();
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let bar_rect = ui.max_rect();

        // Fill chrome background
        ui.painter().rect_filled(bar_rect, 0.0, t.bg_chrome);

        // Subtle separator line at bottom of tab bar (active tab seamlessly blends into terminal bg!)
        ui.painter().line_segment(
            [
                pos2(bar_rect.left(), bar_rect.bottom() - 0.5),
                pos2(bar_rect.right(), bar_rect.bottom() - 0.5),
            ],
            Stroke::new(1.0_f32, t.border.gamma_multiply(0.55)),
        );

        let mut close_tab_idx: Option<usize> = None;
        let mut switch_tab_idx: Option<usize> = None;
        let mut spawn_profile: Option<ShellProfile> = None;
        let mut new_theme_idx: Option<usize> = None;
        let mut cycle_cursor = false;
        let mut toggle_status = false;

        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
            ui.add_space(10.0);

            // Brand / custom app icon
            let (icon_rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
            if let Some(ref tex) = self.app_icon {
                ui.painter().image(
                    tex.id(),
                    icon_rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                ui.painter().rect_filled(icon_rect, 6.0, t.accent.gamma_multiply(0.22));
                ui.painter().text(
                    icon_rect.center(),
                    Align2::CENTER_CENTER,
                    ">_",
                    FontId::new(10.5, FontFamily::Monospace),
                    t.accent,
                );
            }
            ui.add_space(6.0);

            // Right-side fixed buttons width reservation
            let right_controls_w = 225.0;
            let max_tabs_area_w = (bar_rect.width() - 48.0 - right_controls_w - 64.0).max(120.0);
            let tab_count = self.tabs.len().max(1) as f32;
            let tab_w = (max_tabs_area_w / tab_count).clamp(100.0, 260.0);
            let tab_h = 30.0;

            for i in 0..self.tabs.len() {
                let is_active = i == self.active_tab;
                let tab_id = self.tabs[i].id;
                let title = self.tabs[i].display_title();
                let badge = self.tabs[i].profile.short_badge;
                let badge_color = self.tabs[i].profile.badge_color;
                let is_exited = self.tabs[i].is_exited();

                let (rect, resp) = ui.allocate_exact_size(vec2(tab_w, tab_h), Sense::click());
                let hovered = resp.hovered();

                // Align tab bottom slightly lower when active so it merges seamlessly with the terminal
                let draw_rect = Rect::from_min_max(
                    pos2(rect.left(), bar_rect.bottom() - tab_h),
                    pos2(rect.right(), bar_rect.bottom() + if is_active { 1.0 } else { -2.0 }),
                );

                let bg_color = if is_active {
                    t.bg_tab_active
                } else if hovered {
                    t.bg_tab_hover
                } else {
                    Color32::TRANSPARENT
                };

                let rounding = if is_active {
                    CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }
                } else {
                    CornerRadius::same(7)
                };

                ui.painter().rect_filled(draw_rect, rounding, bg_color);

                if is_active {
                    // Subtle border around active tab (top/left/right)
                    ui.painter().line_segment(
                        [draw_rect.left_top() + vec2(8.0, 0.5), draw_rect.right_top() + vec2(-8.0, 0.5)],
                        Stroke::new(2.0_f32, t.accent),
                    );
                }

                // Shell badge pill
                let badge_rect = Rect::from_center_size(
                    pos2(draw_rect.left() + 17.0, draw_rect.center().y),
                    vec2(20.0, 16.0),
                );
                let dot_color = if is_exited { t.text_muted } else { badge_color };
                ui.painter().rect_filled(badge_rect, 4.0, dot_color.gamma_multiply(0.2));
                ui.painter().text(
                    badge_rect.center(),
                    Align2::CENTER_CENTER,
                    badge,
                    FontId::new(9.0, FontFamily::Monospace),
                    dot_color,
                );

                // Close button area on right of tab
                let close_rect = Rect::from_center_size(
                    pos2(draw_rect.right() - 14.0, draw_rect.center().y),
                    vec2(18.0, 18.0),
                );
                let pointer_pos = ui.input(|inp| inp.pointer.hover_pos());
                let close_hovered = pointer_pos.map_or(false, |p| close_rect.contains(p));
                let show_close = is_active || hovered;

                if show_close {
                    if close_hovered {
                        ui.painter().rect_filled(close_rect, 4.0, t.border);
                    }
                    ui.painter().text(
                        close_rect.center(),
                        Align2::CENTER_CENTER,
                        "×",
                        FontId::new(14.0, FontFamily::Proportional),
                        if close_hovered { t.text_primary } else { t.text_muted },
                    );
                }

                // Title or inline rename input
                let is_renaming = self.renaming_tab.as_ref().map(|(id, _)| *id) == Some(tab_id);
                if is_renaming {
                    if let Some((_, ref mut buf)) = self.renaming_tab {
                        let edit_rect = Rect::from_min_max(
                            pos2(badge_rect.right() + 5.0, draw_rect.top() + 5.0),
                            pos2(close_rect.left() - 3.0, draw_rect.bottom() - 5.0),
                        );
                        let edit_resp = ui.put(
                            edit_rect,
                            egui::TextEdit::singleline(buf)
                                .font(FontId::new(12.0, FontFamily::Proportional))
                                .frame(true),
                        );
                        edit_resp.request_focus();
                        if edit_resp.lost_focus() || ui.input(|inp| inp.key_pressed(Key::Enter)) {
                            let new_title = buf.trim().to_string();
                            self.tabs[i].custom_title = if new_title.is_empty() {
                                None
                            } else {
                                Some(new_title)
                            };
                            self.renaming_tab = None;
                        } else if ui.input(|inp| inp.key_pressed(Key::Escape)) {
                            self.renaming_tab = None;
                        }
                    }
                } else {
                    let text_clip = Rect::from_min_max(
                        pos2(badge_rect.right() + 7.0, draw_rect.top()),
                        pos2(
                            if show_close { close_rect.left() - 4.0 } else { draw_rect.right() - 8.0 },
                            draw_rect.bottom(),
                        ),
                    );
                    let display = if is_exited {
                        format!("[×] {title}")
                    } else {
                        title
                    };
                    let text_color = if is_active {
                        t.text_primary
                    } else if hovered {
                        t.text_primary.gamma_multiply(0.9)
                    } else {
                        t.text_muted
                    };
                    ui.painter().with_clip_rect(text_clip).text(
                        pos2(text_clip.left(), draw_rect.center().y),
                        Align2::LEFT_CENTER,
                        display,
                        FontId::new(12.5, FontFamily::Proportional),
                        text_color,
                    );
                }

                // Handle clicks
                if resp.clicked_by(egui::PointerButton::Middle) {
                    close_tab_idx = Some(i);
                } else if resp.double_clicked() && !close_hovered {
                    self.renaming_tab = Some((tab_id, self.tabs[i].display_title()));
                } else if resp.clicked() {
                    if close_hovered && show_close {
                        close_tab_idx = Some(i);
                    } else {
                        switch_tab_idx = Some(i);
                    }
                }

                // Right-click context menu on tab
                let has_custom = self.tabs[i].custom_title.is_some();
                resp.context_menu(|ui| {
                    ui.set_min_width(175.0);
                    if ui.button("Переименовать").clicked() {
                        self.renaming_tab = Some((tab_id, self.tabs[i].display_title()));
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(has_custom, egui::Button::new("Сбросить название"))
                        .clicked()
                    {
                        self.tabs[i].custom_title = None;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Закрыть вкладку").clicked() {
                        close_tab_idx = Some(i);
                        ui.close_menu();
                    }
                });
            }

            // New tab '+' button
            let (plus_rect, plus_resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
            if plus_resp.hovered() {
                ui.painter().rect_filled(plus_rect, 6.0, t.bg_tab_hover);
            }
            ui.painter().text(
                plus_rect.center(),
                Align2::CENTER_CENTER,
                "+",
                FontId::new(17.0, FontFamily::Proportional),
                if plus_resp.hovered() { t.text_primary } else { t.text_muted },
            );
            if plus_resp.on_hover_text("Новая вкладка (Ctrl+Shift+T)").clicked() {
                spawn_profile = Some(self.shells[0].clone());
            }

            // Shell picker dropdown '▾' (clean borderless style matching '+')
            let shell_popup_id = ui.make_persistent_id("shell_picker_popup");
            let (drop_rect, drop_resp) = ui.allocate_exact_size(vec2(22.0, 26.0), Sense::click());
            if drop_resp.hovered() || ui.memory(|m| m.is_popup_open(shell_popup_id)) {
                ui.painter().rect_filled(drop_rect, 6.0, t.bg_tab_hover);
            }
            ui.painter().text(
                drop_rect.center(),
                Align2::CENTER_CENTER,
                "▾",
                FontId::new(11.0, FontFamily::Proportional),
                if drop_resp.hovered() { t.text_primary } else { t.text_muted },
            );
            if drop_resp.clicked() {
                ui.memory_mut(|m| m.toggle_popup(shell_popup_id));
            }
            drop_resp.clone().on_hover_text("Выбрать оболочку");
            egui::popup::popup_below_widget(
                ui,
                shell_popup_id,
                &drop_resp,
                egui::PopupCloseBehavior::CloseOnClickOutside,
                |ui| {
                    ui.set_min_width(195.0);
                    ui.label(
                        egui::RichText::new("Открыть вкладку")
                            .size(11.0)
                            .color(t.text_muted),
                    );
                    ui.separator();
                    for profile in &self.shells {
                        let row = ui.horizontal(|ui| {
                            let (br, _) = ui.allocate_exact_size(vec2(22.0, 16.0), Sense::hover());
                            ui.painter().rect_filled(br, 4.0, profile.badge_color.gamma_multiply(0.22));
                            ui.painter().text(
                                br.center(),
                                Align2::CENTER_CENTER,
                                profile.short_badge,
                                FontId::new(9.0, FontFamily::Monospace),
                                profile.badge_color,
                            );
                            ui.button(profile.name).clicked()
                        });
                        if row.inner {
                            spawn_profile = Some(profile.clone());
                            ui.memory_mut(|m| m.close_popup());
                        }
                    }
                },
            );

            // Draggable empty space between tabs and window buttons
            let remaining = (bar_rect.right() - ui.cursor().left() - right_controls_w).max(16.0);
            let (_, drag_resp) = ui.allocate_exact_size(vec2(remaining, bar_rect.height()), Sense::click_and_drag());
            if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if drag_resp.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
            }

            // Right-aligned toolbar & window controls
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                // Close button
                let (c_rect, c_resp) = ui.allocate_exact_size(vec2(44.0, bar_rect.height()), Sense::click());
                if c_resp.hovered() {
                    ui.painter().rect_filled(c_rect, 0.0, t.close_hover);
                }
                ui.painter().text(
                    c_rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::new(18.0, FontFamily::Proportional),
                    if c_resp.hovered() { Color32::WHITE } else { t.text_muted },
                );
                if c_resp.clicked() {
                    self.should_exit = true;
                }

                // Maximize / Restore button
                let (m_rect, m_resp) = ui.allocate_exact_size(vec2(44.0, bar_rect.height()), Sense::click());
                if m_resp.hovered() {
                    ui.painter().rect_filled(m_rect, 0.0, t.bg_tab_hover);
                }
                let m_icon_rect = Rect::from_center_size(m_rect.center(), vec2(10.0, 10.0));
                let m_col = if m_resp.hovered() { t.text_primary } else { t.text_muted };
                ui.painter().rect_stroke(m_icon_rect, 1.0, Stroke::new(1.2_f32, m_col), StrokeKind::Inside);
                if is_maximized {
                    ui.painter().rect_stroke(
                        m_icon_rect.translate(vec2(2.0, -2.0)),
                        1.0,
                        Stroke::new(1.0_f32, m_col.gamma_multiply(0.7)),
                        StrokeKind::Inside,
                    );
                }
                if m_resp.clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                }

                // Minimize button
                let (min_rect, min_resp) = ui.allocate_exact_size(vec2(44.0, bar_rect.height()), Sense::click());
                if min_resp.hovered() {
                    ui.painter().rect_filled(min_rect, 0.0, t.bg_tab_hover);
                }
                ui.painter().line_segment(
                    [
                        pos2(min_rect.center().x - 5.0, min_rect.center().y + 1.0),
                        pos2(min_rect.center().x + 5.0, min_rect.center().y + 1.0),
                    ],
                    Stroke::new(1.2_f32, if min_resp.hovered() { t.text_primary } else { t.text_muted }),
                );
                if min_resp.clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }

                ui.add_space(6.0);

                // Theme / settings dropdown button (clean borderless dot)
                let theme_popup_id = ui.make_persistent_id("theme_picker_popup");
                let (th_rect, th_resp) = ui.allocate_exact_size(vec2(30.0, 26.0), Sense::click());
                if th_resp.hovered() || ui.memory(|m| m.is_popup_open(theme_popup_id)) {
                    ui.painter().rect_filled(th_rect, 6.0, t.bg_tab_hover);
                }
                ui.painter().circle_filled(th_rect.center(), 4.5, t.accent);
                ui.painter().circle_stroke(
                    th_rect.center(),
                    6.8,
                    Stroke::new(1.0_f32, t.accent.gamma_multiply(0.35)),
                );
                if th_resp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(theme_popup_id));
                }
                th_resp.clone().on_hover_text("Тема и настройки");
                egui::popup::popup_below_widget(
                    ui,
                    theme_popup_id,
                    &th_resp,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        ui.set_min_width(210.0);
                        ui.label(
                            egui::RichText::new("Тема оформления")
                                .size(11.0)
                                .color(t.text_muted),
                        );
                        ui.separator();
                        for (idx, theme_opt) in THEMES.iter().enumerate() {
                            let active = idx == self.theme_idx;
                            let clicked = ui
                                .horizontal(|ui| {
                                    let (sw, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                    ui.painter().rect_filled(sw, 4.0, theme_opt.bg);
                                    ui.painter().rect_stroke(
                                        sw,
                                        4.0,
                                        Stroke::new(1.5_f32, theme_opt.accent),
                                        StrokeKind::Inside,
                                    );
                                    ui.selectable_label(active, theme_opt.name).clicked()
                                })
                                .inner;
                            if clicked {
                                new_theme_idx = Some(idx);
                                ui.memory_mut(|m| m.close_popup());
                            }
                        }
                        ui.separator();
                        if ui
                            .button(format!("Курсор: {}", self.cursor_style.label()))
                            .clicked()
                        {
                            cycle_cursor = true;
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if ui
                            .button(if self.show_status_bar {
                                "Скрыть статус-бар"
                            } else {
                                "Показать статус-бар"
                            })
                            .clicked()
                        {
                            toggle_status = true;
                            ui.memory_mut(|m| m.close_popup());
                        }
                        ui.separator();
                        if ui.button("Горячие клавиши").clicked() {
                            self.show_shortcuts = !self.show_shortcuts;
                            ui.memory_mut(|m| m.close_popup());
                        }
                    },
                );
            });
        });

        if let Some(idx) = switch_tab_idx {
            self.active_tab = idx;
        }
        if let Some(idx) = close_tab_idx {
            self.close_tab(idx);
        }
        if let Some(profile) = spawn_profile {
            self.new_tab(profile, ctx);
        }
        if let Some(idx) = new_theme_idx {
            self.theme_idx = idx;
            self.apply_egui_visuals(ctx);
            self.set_toast(THEMES[idx].name);
        }
        if cycle_cursor {
            self.cursor_style = self.cursor_style.next();
            self.set_toast(format!("Курсор: {}", self.cursor_style.label()));
        }
        if toggle_status {
            self.show_status_bar = !self.show_status_bar;
        }
    }

    fn draw_status_bar(&mut self, ui: &mut egui::Ui) {
        let t = self.theme().clone();
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, t.bg_chrome);
        ui.painter().line_segment(
            [pos2(rect.left(), rect.top() + 0.5), pos2(rect.right(), rect.top() + 0.5)],
            Stroke::new(1.0_f32, t.border.gamma_multiply(0.55)),
        );

        let (shell_name, badge_color, rows, cols, scroll_offset) = if let Some(tab) = self.tabs.get(self.active_tab) {
            (
                tab.profile.name,
                tab.profile.badge_color,
                tab.rows,
                tab.cols,
                tab.scroll_offset,
            )
        } else {
            return;
        };

        let mut jump_bottom = false;

        ui.horizontal_centered(|ui| {
            ui.add_space(12.0);
            let (dot, _) = ui.allocate_exact_size(vec2(7.0, 7.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.2, badge_color);
            ui.label(
                egui::RichText::new(shell_name)
                    .size(11.0)
                    .color(t.text_muted),
            );
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(format!("{cols}×{rows}"))
                    .size(11.0)
                    .color(t.text_muted.gamma_multiply(0.8)),
            );

            if scroll_offset > 0 {
                ui.add_space(10.0);
                if ui
                    .small_button(
                        egui::RichText::new(format!("↑ +{scroll_offset} строк (вниз)"))
                            .size(10.5)
                            .color(t.accent),
                    )
                    .clicked()
                {
                    jump_bottom = true;
                }
            }

            // Transient toast message
            if let Some((ref msg, ts)) = self.status_toast {
                if ts.elapsed() < std::time::Duration::from_secs(2) {
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new(msg)
                            .size(11.0)
                            .color(t.accent),
                    );
                } else {
                    self.status_toast = None;
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(format!("{:.0}px", self.font_size))
                        .size(11.0)
                        .color(t.text_muted.gamma_multiply(0.8)),
                );
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(t.name)
                        .size(11.0)
                        .color(t.text_muted),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("Вкладок: {}", self.tabs.len()))
                        .size(11.0)
                        .color(t.text_muted.gamma_multiply(0.8)),
                );
            });
        });

        if jump_bottom {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.set_scroll_offset(0);
            }
        }
    }

    fn handle_edge_resize(&self, ctx: &egui::Context) {
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if is_maximized {
            return;
        }
        let Some(rect) = ctx.input(|i| i.viewport().inner_rect) else {
            return;
        };
        let rect = Rect::from_min_size(pos2(0.0, 0.0), rect.size());
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let margin = 5.0;
        let left = pos.x <= rect.left() + margin;
        let right = pos.x >= rect.right() - margin;
        let top = pos.y <= rect.top() + margin;
        let bottom = pos.y >= rect.bottom() - margin;

        let dir = match (left, right, top, bottom) {
            (true, false, true, false) => Some(ResizeDirection::NorthWest),
            (false, true, true, false) => Some(ResizeDirection::NorthEast),
            (true, false, false, true) => Some(ResizeDirection::SouthWest),
            (false, true, false, true) => Some(ResizeDirection::SouthEast),
            (true, false, false, false) => Some(ResizeDirection::West),
            (false, true, false, false) => Some(ResizeDirection::East),
            (false, false, true, false) => Some(ResizeDirection::North),
            (false, false, false, true) => Some(ResizeDirection::South),
            _ => None,
        };

        if let Some(d) = dir {
            let icon = match d {
                ResizeDirection::NorthWest | ResizeDirection::SouthEast => egui::CursorIcon::ResizeNwSe,
                ResizeDirection::NorthEast | ResizeDirection::SouthWest => egui::CursorIcon::ResizeNeSw,
                ResizeDirection::West | ResizeDirection::East => egui::CursorIcon::ResizeHorizontal,
                ResizeDirection::North | ResizeDirection::South => egui::CursorIcon::ResizeVertical,
            };
            ctx.set_cursor_icon(icon);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
            }
        }
    }
}

impl eframe::App for LumenApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.should_exit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        // Sync dynamic OSC titles & exit statuses
        for tab in &mut self.tabs {
            tab.sync_from_screen();
        }

        // Native frameless edge resizing
        self.handle_edge_resize(ctx);

        // Handle keyboard input for terminal & app shortcuts
        self.handle_keyboard(ctx);

        // Handle drag & drop files/images onto the terminal
        self.handle_dropped_files(ctx);

        let window_focused = ctx.input(|i| i.focused);
        let t = self.theme().clone();

        // Integrated custom titlebar with tabs
        egui::TopBottomPanel::top("tab_bar")
            .exact_height(38.0)
            .frame(egui::Frame::NONE.fill(t.bg_chrome))
            .show(ctx, |ui| {
                self.draw_titlebar(ui, ctx);
            });

        // Subtle bottom status bar
        if self.show_status_bar {
            egui::TopBottomPanel::bottom("status_bar")
                .exact_height(24.0)
                .frame(egui::Frame::NONE.fill(t.bg_chrome))
                .show(ctx, |ui| {
                    self.draw_status_bar(ui);
                });
        }

        // Main terminal canvas
        let mut action = ContextAction::None;
        let mut scroll_delta = 0i32;
        let mut scroll_grid_pos: Option<GridPos> = None;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(t.bg))
            .show(ctx, |ui| {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    let out = render_terminal(
                        ui,
                        tab,
                        &t,
                        self.font_size,
                        self.cursor_style,
                        window_focused,
                    );
                    action = out.context_action;
                    scroll_delta = out.scroll_delta_lines;
                    scroll_grid_pos = out.scroll_grid_pos;
                }
            });

        if scroll_delta != 0 {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.scroll_wheel(scroll_delta, scroll_grid_pos);
            }
        }

        // Process context menu actions
        match action {
            ContextAction::None => {}
            ContextAction::Copy => self.copy_selection(ctx),
            ContextAction::Paste => {
                self.paste_clipboard();
            }
            ContextAction::SelectAll => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.selection = Some(Selection {
                        anchor: GridPos { row: 0, col: 0 },
                        cursor: GridPos {
                            row: tab.rows.saturating_sub(1),
                            col: tab.cols.saturating_sub(1),
                        },
                    });
                }
            }
            ContextAction::Clear => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.clear_screen();
                }
            }
            ContextAction::NewTab => {
                let p = self.shells[0].clone();
                self.new_tab(p, ctx);
            }
            ContextAction::Restart => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.spawn_shell();
                }
            }
            ContextAction::ZoomIn => self.zoom(1.0),
            ContextAction::ZoomOut => self.zoom(-1.0),
            ContextAction::ZoomReset => {
                self.font_size = DEFAULT_FONT_SIZE;
                self.set_toast(format!("Шрифт {:.0}px", self.font_size));
            }
            ContextAction::CycleCursor => {
                self.cursor_style = self.cursor_style.next();
                self.set_toast(format!("Курсор: {}", self.cursor_style.label()));
            }
        }

        // Shortcuts overlay window
        if self.show_shortcuts {
            let mut open = self.show_shortcuts;
            egui::Window::new("Горячие клавиши")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    egui::Grid::new("shortcuts_grid")
                        .num_columns(2)
                        .spacing([24.0, 6.0])
                        .show(ui, |ui| {
                            let items = [
                                ("Ctrl+Shift+T", "Новая вкладка"),
                                ("Ctrl+Shift+W", "Закрыть вкладку"),
                                ("Ctrl+Tab / Shift+Tab", "Следующая / предыдущая вкладка"),
                                ("Ctrl+1..9", "Перейти к вкладке 1–9"),
                                ("Двойной клик по вкладке", "Переименовать вкладку"),
                                ("Средний клик по вкладке", "Закрыть вкладку"),
                                ("Ctrl+Shift+C / Ctrl+C*", "Копировать выделенное"),
                                ("Ctrl+Shift+V / Shift+Ins", "Вставить из буфера"),
                                ("Ctrl+V / перетаскивание", "Вставить текст, картинку или путь"),
                                ("Ctrl+Shift+K", "Очистить экран и историю"),
                                ("Shift+PgUp / PgDn", "Прокрутка истории"),
                                ("Ctrl + / - / 0", "Масштаб шрифта"),
                                ("F11", "Развернуть / восстановить"),
                            ];
                            for (key, desc) in items {
                                ui.label(
                                    egui::RichText::new(key)
                                        .font(FontId::new(12.0, FontFamily::Monospace))
                                        .color(t.accent),
                                );
                                ui.label(egui::RichText::new(desc).size(12.5).color(t.text_primary));
                                ui.end_row();
                            }
                        });
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("* Ctrl+C копирует, если есть выделение, иначе отправляет SIGINT.")
                            .size(11.0)
                            .color(t.text_muted),
                    );
                });
            self.show_shortcuts = open;
        }

        // Drag & drop hover overlay
        let is_hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if is_hovering_files {
            let screen_rect = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_overlay"),
            ));
            painter.rect_filled(
                screen_rect.shrink(6.0),
                10.0,
                t.bg.gamma_multiply(0.86),
            );
            painter.rect_stroke(
                screen_rect.shrink(10.0),
                10.0,
                Stroke::new(2.0_f32, t.accent),
                StrokeKind::Inside,
            );
            painter.text(
                screen_rect.center(),
                Align2::CENTER_CENTER,
                "Отпустите файл или картинку, чтобы вставить путь",
                FontId::new(16.0, FontFamily::Proportional),
                t.text_primary,
            );
        }

        // Crisp 1px window border when not maximized
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if !is_maximized {
            let screen_rect = ctx.screen_rect();
            ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("window_border"),
            ))
            .rect_stroke(
                screen_rect,
                0.0,
                Stroke::new(1.0_f32, t.border.gamma_multiply(0.9)),
                StrokeKind::Inside,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::quote_path;

    #[test]
    fn quote_path_handles_spaces_and_specials() {
        assert_eq!(quote_path(r"C:\tmp\img.png"), r"C:\tmp\img.png");
        assert_eq!(quote_path(r"C:\My Photos\cat 1.png"), r#""C:\My Photos\cat 1.png""#);
        assert_eq!(quote_path(r"C:\dir\a&b.png"), r#""C:\dir\a&b.png""#);
    }
}

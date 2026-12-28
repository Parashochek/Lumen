use crate::shell::ShellProfile;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const MAX_SCROLLBACK: usize = 5000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridPos {
    pub row: u16,
    pub col: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: GridPos,
    pub cursor: GridPos,
}

impl Selection {
    pub fn normalized(&self) -> (GridPos, GridPos) {
        if (self.anchor.row, self.anchor.col) <= (self.cursor.row, self.cursor.col) {
            (self.anchor, self.cursor)
        } else {
            (self.cursor, self.anchor)
        }
    }

    pub fn contains(&self, row: u16, col: u16) -> bool {
        let (start, end) = self.normalized();
        if row < start.row || row > end.row {
            return false;
        }
        if start.row == end.row {
            col >= start.col && col <= end.col
        } else if row == start.row {
            col >= start.col
        } else if row == end.row {
            col <= end.col
        } else {
            true
        }
    }

    pub fn is_single_empty(&self) -> bool {
        self.anchor == self.cursor
    }
}

pub struct TerminalTab {
    pub id: u64,
    pub profile: ShellProfile,
    pub custom_title: Option<String>,
    pub dynamic_title: String,
    pub parser: Arc<Mutex<vt100::Parser>>,
    pub pty_master: Option<Box<dyn MasterPty + Send>>,
    pub writer: Arc<Mutex<Option<Box<dyn Write + Send>>>>,
    pub child: Option<Box<dyn Child + Send + Sync>>,
    pub exited: Arc<AtomicBool>,
    pub exit_status_text: Arc<Mutex<Option<String>>>,
    pub rows: u16,
    pub cols: u16,
    pub scroll_offset: usize,
    pub selection: Option<Selection>,
    pub is_selecting: bool,
    pub last_input_time: Instant,
    pub error_message: Option<String>,
    cwd: Option<String>,
    override_program: Option<(String, Vec<String>)>,
    input_line_buf: String,
    auto_title_override: Option<String>,
    ctx: egui::Context,
}

impl TerminalTab {
    pub fn new(
        id: u64,
        profile: ShellProfile,
        rows: u16,
        cols: u16,
        cwd: Option<String>,
        ctx: egui::Context,
    ) -> Self {
        Self::new_with_override(id, profile, rows, cols, cwd, None, ctx)
    }

    pub fn new_with_override(
        id: u64,
        profile: ShellProfile,
        rows: u16,
        cols: u16,
        cwd: Option<String>,
        override_program: Option<(String, Vec<String>)>,
        ctx: egui::Context,
    ) -> Self {
        let cwd = cwd
            .filter(|p| std::path::Path::new(p).is_dir())
            .or_else(|| std::env::var("USERPROFILE").ok());
        let parser = Arc::new(Mutex::new(vt100::Parser::new(rows.max(2), cols.max(10), MAX_SCROLLBACK)));
        let writer: Arc<Mutex<Option<Box<dyn Write + Send>>>> = Arc::new(Mutex::new(None));
        let exited = Arc::new(AtomicBool::new(false));
        let exit_status_text = Arc::new(Mutex::new(None));

        let mut tab = Self {
            id,
            dynamic_title: profile.name.to_string(),
            profile,
            custom_title: None,
            parser,
            pty_master: None,
            writer,
            child: None,
            exited,
            exit_status_text,
            rows: rows.max(2),
            cols: cols.max(10),
            scroll_offset: 0,
            selection: None,
            is_selecting: false,
            last_input_time: Instant::now(),
            error_message: None,
            cwd,
            override_program,
            input_line_buf: String::new(),
            auto_title_override: None,
            ctx,
        };

        tab.spawn_shell();
        tab
    }

    pub fn display_title(&self) -> String {
        if let Some(ref custom) = self.custom_title {
            if !custom.trim().is_empty() {
                return custom.clone();
            }
        }
        if let Some(ref auto_t) = self.auto_title_override {
            if !auto_t.trim().is_empty() {
                return auto_t.clone();
            }
        }
        format_tab_title(&self.dynamic_title, self.profile.name, self.cwd.as_deref())
    }

    pub fn spawn_shell(&mut self) {
        // Kill any previous process cleanly
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
        }
        *self.writer.lock().unwrap() = None;
        self.pty_master = None;
        self.exited.store(false, Ordering::SeqCst);
        *self.exit_status_text.lock().unwrap() = None;
        self.error_message = None;
        self.scroll_offset = 0;
        self.selection = None;

        {
            let mut p = self.parser.lock().unwrap();
            *p = vt100::Parser::new(self.rows.max(2), self.cols.max(10), MAX_SCROLLBACK);
            if self.override_program.is_none() {
                let banner = crate::welcome::build_welcome_banner(self.profile.name, "Catppuccin Mocha");
                p.process(&banner);
            }
        }

        let pty_system = native_pty_system();
        let size = PtySize {
            rows: self.rows.max(2),
            cols: self.cols.max(10),
            pixel_width: 0,
            pixel_height: 0,
        };

        let pair = match pty_system.openpty(size) {
            Ok(p) => p,
            Err(e) => {
                self.error_message = Some(format!("Не удалось создать ConPTY: {e}"));
                self.exited.store(true, Ordering::SeqCst);
                return;
            }
        };

        let (program, args) = if let Some((ref prog, ref prog_args)) = self.override_program {
            (prog.as_str(), prog_args.as_slice())
        } else {
            (self.profile.program.as_str(), self.profile.args.as_slice())
        };
        let mut cmd = CommandBuilder::new(program);
        for arg in args {
            cmd.arg(arg);
        }
        if let Some(ref cwd) = self.cwd {
            if std::path::Path::new(cwd).is_dir() {
                cmd.cwd(cwd);
            }
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Lumen");

        let child = match pair.slave.spawn_command(cmd) {
            Ok(c) => c,
            Err(e) => {
                self.error_message = Some(format!("Не удалось запустить {}: {e}", self.profile.program));
                self.exited.store(true, Ordering::SeqCst);
                return;
            }
        };
        drop(pair.slave);

        let reader = match pair.master.try_clone_reader() {
            Ok(r) => r,
            Err(e) => {
                self.error_message = Some(format!("Ошибка чтения PTY: {e}"));
                self.exited.store(true, Ordering::SeqCst);
                return;
            }
        };

        let writer = match pair.master.take_writer() {
            Ok(w) => w,
            Err(e) => {
                self.error_message = Some(format!("Ошибка записи PTY: {e}"));
                self.exited.store(true, Ordering::SeqCst);
                return;
            }
        };

        *self.writer.lock().unwrap() = Some(writer);
        self.pty_master = Some(pair.master);
        self.child = Some(child);

        let parser = Arc::clone(&self.parser);
        let exited = Arc::clone(&self.exited);
        let reply_writer = Arc::clone(&self.writer);
        let ctx = self.ctx.clone();

        thread::spawn(move || {
            let mut reader = reader;
            let mut buf = [0u8; 8192];
            let mut scanner = TerminalQueryScanner::new();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let chunk = &buf[..n];
                        let (row, col) = if let Ok(mut p) = parser.lock() {
                            p.process(chunk);
                            let (r, c) = p.screen().cursor_position();
                            (r + 1, c + 1)
                        } else {
                            (1, 1)
                        };

                        // Respond to VT/ConPTY terminal queries ONCE (never replay completed sequences).
                        let replies = scanner.feed(chunk, row, col);
                        if !replies.is_empty() {
                            if let Ok(mut wguard) = reply_writer.lock() {
                                if let Some(ref mut w) = *wguard {
                                    let _ = w.write_all(&replies);
                                    let _ = w.flush();
                                }
                            }
                        }

                        ctx.request_repaint();
                    }
                    Err(e) => {
                        if e.kind() == std::io::ErrorKind::Interrupted {
                            continue;
                        }
                        break;
                    }
                }
            }
            exited.store(true, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }

    pub fn sync_from_screen(&mut self) {
        if let Ok(p) = self.parser.lock() {
            let title = p.screen().title();
            if !title.is_empty() && title != self.dynamic_title {
                self.dynamic_title = title.to_string();
                // Clear temporary /resume placeholder once the app sends a real new OSC title
                if let Some(ref auto_t) = self.auto_title_override {
                    if auto_t == "Resume…" && !looks_like_shell_exe(title) {
                        self.auto_title_override = None;
                    }
                }
            }
        }
        if self.exited.load(Ordering::SeqCst) {
            if let Some(mut child) = self.child.take() {
                if let Ok(status) = child.try_wait() {
                    if let Some(st) = status {
                        *self.exit_status_text.lock().unwrap() = Some(format!("Код выхода: {}", st.exit_code()));
                    }
                }
            }
        }
    }

    pub fn is_exited(&self) -> bool {
        self.exited.load(Ordering::SeqCst)
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        if bytes.is_empty() || self.is_exited() {
            return;
        }
        // Typing snaps view back to bottom
        if self.scroll_offset > 0 {
            self.set_scroll_offset(0);
        }
        self.selection = None;
        self.last_input_time = Instant::now();
        self.track_input_for_title(bytes);

        if let Ok(mut guard) = self.writer.lock() {
            if let Some(ref mut w) = *guard {
                let _ = w.write_all(bytes);
                let _ = w.flush();
            }
        }
    }

    fn track_input_for_title(&mut self, bytes: &[u8]) {
        if let Ok(s) = std::str::from_utf8(bytes) {
            for ch in s.chars() {
                match ch {
                    '\r' | '\n' => {
                        let line = self.input_line_buf.trim().to_string();
                        self.input_line_buf.clear();
                        if !line.is_empty() {
                            self.handle_submitted_command(&line);
                        }
                    }
                    '\x08' | '\x7f' => {
                        self.input_line_buf.pop();
                    }
                    '\x03' | '\x15' => {
                        self.input_line_buf.clear();
                    }
                    c if !c.is_control() => {
                        if self.input_line_buf.len() < 256 {
                            self.input_line_buf.push(c);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn handle_submitted_command(&mut self, line: &str) {
        // Handle `/resume` and `/resume <session/project>`
        if line == "/resume" || line.starts_with("/resume ") {
            let arg = line.strip_prefix("/resume").unwrap_or("").trim();
            if arg.is_empty() {
                // Let the CLI agent's new session title show up cleanly
                self.auto_title_override = Some("Resume…".to_string());
            } else {
                let clean = arg.trim_matches('"').trim_matches('\'');
                self.auto_title_override = Some(format_project_label(clean));
            }
            return;
        }

        // Track `cd <path>` / `Set-Location <path>` so the tab title follows the active project
        let target = line
            .strip_prefix("cd ")
            .or_else(|| line.strip_prefix("CD "))
            .or_else(|| line.strip_prefix("Set-Location "))
            .or_else(|| line.strip_prefix("sl "));
        if let Some(raw_arg) = target {
            let arg = raw_arg.trim().trim_start_matches("/d ").trim_matches('"').trim_matches('\'');
            if !arg.is_empty() && !arg.starts_with('-') {
                let candidate = if arg == "~" {
                    std::env::var("USERPROFILE").ok()
                } else {
                    let p = std::path::Path::new(arg);
                    if p.is_absolute() && p.is_dir() {
                        Some(p.to_string_lossy().into_owned())
                    } else if let Some(ref base) = self.cwd {
                        let joined = std::path::Path::new(base).join(arg);
                        if joined.is_dir() {
                            Some(joined.to_string_lossy().into_owned())
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                if let Some(new_cwd) = candidate {
                    self.cwd = Some(new_cwd);
                    self.auto_title_override = None;
                }
            }
        }
    }

    pub fn paste_text(&mut self, text: &str) {
        if text.is_empty() || self.is_exited() {
            return;
        }
        let bracketed = self
            .parser
            .lock()
            .map(|p| p.screen().bracketed_paste())
            .unwrap_or(false);
        let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
        if bracketed {
            let mut buf = Vec::with_capacity(normalized.len() + 12);
            buf.extend_from_slice(b"\x1b[200~");
            buf.extend_from_slice(normalized.as_bytes());
            buf.extend_from_slice(b"\x1b[201~");
            self.write_bytes(&buf);
        } else {
            self.write_bytes(normalized.as_bytes());
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        let rows = rows.max(2);
        let cols = cols.max(10);
        if rows == self.rows && cols == self.cols {
            return;
        }
        self.rows = rows;
        self.cols = cols;
        self.selection = None;

        if let Ok(mut p) = self.parser.lock() {
            p.set_size(rows, cols);
        }
        if let Some(ref master) = self.pty_master {
            let _ = master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    pub fn scroll_by(&mut self, delta_lines: i32) {
        self.scroll_wheel(delta_lines, None);
    }

    pub fn scroll_wheel(&mut self, delta_lines: i32, grid_pos: Option<GridPos>) {
        if delta_lines == 0 {
            return;
        }
        let (mouse_mode, mouse_enc, alt, app_cursor, rows, cols) = self
            .parser
            .lock()
            .map(|p| {
                let s = p.screen();
                let (r, c) = s.size();
                (
                    s.mouse_protocol_mode(),
                    s.mouse_protocol_encoding(),
                    s.alternate_screen(),
                    s.application_cursor(),
                    r,
                    c,
                )
            })
            .unwrap_or((
                vt100::MouseProtocolMode::None,
                vt100::MouseProtocolEncoding::Default,
                false,
                false,
                self.rows,
                self.cols,
            ));

        let count = delta_lines.unsigned_abs().min(6);
        let up = delta_lines > 0;

        // 1. If the running app requested mouse tracking (e.g. Claude Code, Gemini CLI, vim, htop),
        //    send real mouse wheel escape sequences at the hovered cell coordinate.
        if mouse_mode != vt100::MouseProtocolMode::None {
            let pos = grid_pos.unwrap_or(GridPos {
                row: rows / 2,
                col: cols / 2,
            });
            let col1 = (pos.col + 1).min(cols.max(1));
            let row1 = (pos.row + 1).min(rows.max(1));
            let btn: u8 = if up { 64 } else { 65 };
            let mut buf = Vec::new();
            for _ in 0..count {
                match mouse_enc {
                    vt100::MouseProtocolEncoding::Sgr => {
                        buf.extend_from_slice(format!("\x1b[<{btn};{col1};{row1}M").as_bytes());
                    }
                    _ => {
                        let cb = btn.saturating_add(32);
                        let cx = (col1.min(223) as u8).saturating_add(32);
                        let cy = (row1.min(223) as u8).saturating_add(32);
                        buf.extend_from_slice(&[0x1b, b'[', b'M', cb, cx, cy]);
                    }
                }
            }
            self.write_bytes(&buf);
            return;
        }

        // 2. Alternate screen without mouse tracking: send arrow keys.
        if alt {
            let seq: &[u8] = match (up, app_cursor) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1b[A",
                (false, true) => b"\x1bOB",
                (false, false) => b"\x1b[B",
            };
            let mut buf = Vec::with_capacity(seq.len() * count as usize);
            for _ in 0..count {
                buf.extend_from_slice(seq);
            }
            self.write_bytes(&buf);
            return;
        }

        // 3. Normal screen: scroll history buffer.
        let target = if up {
            self.scroll_offset.saturating_add(delta_lines as usize)
        } else {
            self.scroll_offset.saturating_sub(delta_lines.unsigned_abs() as usize)
        };
        self.set_scroll_offset(target);
        self.selection = None;
    }

    pub fn set_scroll_offset(&mut self, offset: usize) {
        if let Ok(mut p) = self.parser.lock() {
            p.set_scrollback(offset);
            self.scroll_offset = p.screen().scrollback();
        }
    }

    pub fn max_scrollback_available(&self) -> usize {
        if let Ok(mut p) = self.parser.lock() {
            let prev = p.screen().scrollback();
            p.set_scrollback(MAX_SCROLLBACK);
            let max = p.screen().scrollback();
            p.set_scrollback(prev);
            max
        } else {
            0
        }
    }

    pub fn clear_screen(&mut self) {
        if !self.is_exited() {
            // Send Ctrl+L or reset scrollback
            self.set_scroll_offset(0);
            self.selection = None;
            let mut p = self.parser.lock().unwrap();
            *p = vt100::Parser::new(self.rows, self.cols, MAX_SCROLLBACK);
            drop(p);
            self.write_bytes(b"\x0c");
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        let sel = self.selection?;
        if sel.is_single_empty() {
            return None;
        }
        let (start, end) = sel.normalized();
        let p = self.parser.lock().ok()?;
        let screen = p.screen();
        let mut lines = Vec::new();

        for row in start.row..=end.row {
            let c_start = if row == start.row { start.col } else { 0 };
            let c_end = if row == end.row {
                end.col.min(self.cols.saturating_sub(1))
            } else {
                self.cols.saturating_sub(1)
            };
            let mut line = String::new();
            for col in c_start..=c_end {
                if let Some(cell) = screen.cell(row, col) {
                    if cell.is_wide_continuation() {
                        continue;
                    }
                    let contents = cell.contents();
                    if contents.is_empty() {
                        line.push(' ');
                    } else {
                        line.push_str(&contents);
                    }
                }
            }
            lines.push(line.trim_end().to_string());
        }

        let result = lines.join("\n");
        if result.is_empty() {
            None
        } else {
            Some(result)
        }
    }

    pub fn select_word_at(&mut self, pos: GridPos) {
        if let Ok(p) = self.parser.lock() {
            let screen = p.screen();
            let is_word_char = |s: &str| {
                s.chars().next().map_or(false, |c| {
                    c.is_alphanumeric() || c == '_' || c == '-' || c == '.' || c == '\\' || c == '/' || c == ':'
                })
            };
            let mut start = pos.col;
            let mut end = pos.col;

            if let Some(cell) = screen.cell(pos.row, pos.col) {
                if !is_word_char(&cell.contents()) {
                    self.selection = Some(Selection {
                        anchor: pos,
                        cursor: pos,
                    });
                    return;
                }
            }

            while start > 0 {
                if let Some(cell) = screen.cell(pos.row, start - 1) {
                    if is_word_char(&cell.contents()) {
                        start -= 1;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            while end + 1 < self.cols {
                if let Some(cell) = screen.cell(pos.row, end + 1) {
                    if is_word_char(&cell.contents()) {
                        end += 1;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            self.selection = Some(Selection {
                anchor: GridPos { row: pos.row, col: start },
                cursor: GridPos { row: pos.row, col: end },
            });
        }
    }

    pub fn select_line_at(&mut self, row: u16) {
        self.selection = Some(Selection {
            anchor: GridPos { row, col: 0 },
            cursor: GridPos {
                row,
                col: self.cols.saturating_sub(1),
            },
        });
    }

    pub fn cursor_should_be_solid(&self) -> bool {
        self.last_input_time.elapsed() < Duration::from_millis(550)
    }

    pub fn application_cursor(&self) -> bool {
        self.parser
            .lock()
            .map(|p| p.screen().application_cursor())
            .unwrap_or(false)
    }

    /// Finds an `http://` or `https://` URL spanning the given screen row and column.
    /// Returns `(url, start_col, end_col_inclusive)`.
    pub fn url_at(&self, pos: GridPos) -> Option<(String, u16, u16)> {
        let p = self.parser.lock().ok()?;
        let screen = p.screen();
        let (_, cols) = screen.size();
        let mut row_chars = Vec::with_capacity(cols as usize);
        for c in 0..cols {
            let s = screen.cell(pos.row, c).map(|cell| cell.contents()).unwrap_or_default();
            let ch = s.chars().next().unwrap_or(' ');
            row_chars.push(ch);
        }
        find_url_in_row(&row_chars, pos.col)
    }
}

fn find_url_in_row(chars: &[char], col: u16) -> Option<(String, u16, u16)> {
    let row_str: String = chars.iter().collect();
    let target = col as usize;
    for scheme in ["https://", "http://"] {
        let mut search_from = 0;
        while let Some(rel) = row_str[search_from..].find(scheme) {
            let byte_start = search_from + rel;
            let char_start = row_str[..byte_start].chars().count();
            let mut char_end = char_start;
            for ch in chars[char_start..].iter() {
                if ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | '`' | ')' | ']') {
                    break;
                }
                char_end += 1;
            }
            // Trim common trailing punctuation
            while char_end > char_start
                && matches!(chars[char_end - 1], '.' | ',' | ';' | ':' | '!' | '?')
            {
                char_end -= 1;
            }
            if target >= char_start && target < char_end && char_end > char_start + scheme.len() {
                let url: String = chars[char_start..char_end].iter().collect();
                return Some((url, char_start as u16, (char_end - 1) as u16));
            }
            search_from = byte_start + scheme.len();
        }
    }
    None
}

impl Drop for TerminalTab {
    fn drop(&mut self) {
        *self.writer.lock().unwrap() = None;
        self.pty_master = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScanState {
    Ground,
    Esc,
    Csi,
}

/// Stateful scanner for ANSI terminal queries (DSR/DA) that handles sequences split
/// across PTY read chunks while guaranteeing each query is answered **exactly once**.
/// Replaying a completed `\x1b[6n` would inject phantom `\x1b[row;colR` bytes into stdin,
/// swallowing the user's next keypress or dismissing `pause`/`choice`/interactive prompts!
struct TerminalQueryScanner {
    state: ScanState,
    params: Vec<u8>,
}

impl TerminalQueryScanner {
    fn new() -> Self {
        Self {
            state: ScanState::Ground,
            params: Vec::with_capacity(16),
        }
    }

    fn feed(&mut self, data: &[u8], cursor_row_1: u16, cursor_col_1: u16) -> Vec<u8> {
        let mut out = Vec::new();
        for &b in data {
            match self.state {
                ScanState::Ground => {
                    if b == 0x1b {
                        self.state = ScanState::Esc;
                    }
                }
                ScanState::Esc => {
                    if b == b'[' {
                        self.state = ScanState::Csi;
                        self.params.clear();
                    } else if b == 0x1b {
                        self.state = ScanState::Esc;
                    } else {
                        self.state = ScanState::Ground;
                    }
                }
                ScanState::Csi => {
                    if (0x40..=0x7E).contains(&b) {
                        // Final byte of CSI sequence — inspect once and return to Ground.
                        match (self.params.as_slice(), b) {
                            (b"6", b'n') => {
                                out.extend_from_slice(
                                    format!("\x1b[{cursor_row_1};{cursor_col_1}R").as_bytes(),
                                );
                            }
                            (b"5", b'n') => {
                                out.extend_from_slice(b"\x1b[0n");
                            }
                            (b"" | b"0", b'c') => {
                                out.extend_from_slice(b"\x1b[?62;22c");
                            }
                            (b">" | b">0", b'c') => {
                                out.extend_from_slice(b"\x1b[>0;10;1c");
                            }
                            _ => {}
                        }
                        self.params.clear();
                        self.state = ScanState::Ground;
                    } else if b == 0x1b {
                        self.params.clear();
                        self.state = ScanState::Esc;
                    } else if self.params.len() < 16 {
                        self.params.push(b);
                    } else {
                        self.params.clear();
                        self.state = ScanState::Ground;
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
fn collect_terminal_replies(data: &[u8], cursor_row_1: u16, cursor_col_1: u16) -> Vec<u8> {
    TerminalQueryScanner::new().feed(data, cursor_row_1, cursor_col_1)
}

fn friendly_shell_name(profile_name: &str) -> &str {
    match profile_name {
        "Windows PowerShell" => "PowerShell",
        "Command Prompt" => "CMD",
        other => other,
    }
}

fn format_project_label(name: &str) -> String {
    match name.trim().to_ascii_lowercase().as_str() {
        "pisyn" | "lumenterm" | "lumen" => "Lumen".to_string(),
        "desktop" => "Рабочий стол".to_string(),
        "downloads" => "Загрузки".to_string(),
        "documents" => "Документы".to_string(),
        _ => name.trim().to_string(),
    }
}

fn short_folder_label(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches(['\\', '/']);
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        let home_trim = home.trim_end_matches(['\\', '/']);
        if trimmed.eq_ignore_ascii_case(home_trim) {
            return "~".to_string();
        }
    }
    // Drive root like "C:" or "C:\"
    if trimmed.len() == 2 && trimmed.ends_with(':') {
        return format!("{trimmed}\\");
    }
    let raw_name = std::path::Path::new(trimmed)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| trimmed.to_string());
    format_project_label(&raw_name)
}

fn looks_like_shell_exe(s: &str) -> bool {
    let lower = s.trim().to_ascii_lowercase();
    let base = lower.rsplit(['\\', '/']).next().unwrap_or(&lower);
    let stem = base.strip_suffix(".exe").unwrap_or(base);
    matches!(stem, "powershell" | "pwsh" | "cmd" | "bash" | "wsl" | "sh" | "windows powershell" | "command prompt")
}

/// Converts raw OSC/ConPTY window titles (often full paths like
/// `C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe`) into concise,
/// human-readable tab labels such as `PowerShell — ~` or `CMD — ping`.
pub fn format_tab_title(raw_title: &str, profile_name: &str, cwd: Option<&str>) -> String {
    let shell_label = friendly_shell_name(profile_name);
    let mut t = raw_title.trim();

    let mut admin = false;
    for prefix in ["Administrator: ", "Администратор: ", "Select ", "Выбор "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            if prefix.starts_with("Admin") || prefix.starts_with("Админ") {
                admin = true;
            }
            t = rest.trim();
        }
    }

    let core = if t.is_empty() || looks_like_shell_exe(t) {
        if let Some(folder) = cwd.map(short_folder_label).filter(|s| !s.is_empty()) {
            if folder == "~" {
                format!("{shell_label} — ~")
            } else {
                folder
            }
        } else {
            shell_label.to_string()
        }
    } else if let Some((left, right)) = t.split_once(" - ") {
        if looks_like_shell_exe(left) {
            let cmd = right.trim();
            if cmd.is_empty() {
                shell_label.to_string()
            } else {
                format!("{shell_label} — {cmd}")
            }
        } else {
            t.to_string()
        }
    } else if (t.contains('\\') || t.contains('/')) && !t.contains(' ') {
        // Pure filesystem path (e.g. C:\Users\User\project) -> show project name cleanly
        let folder = short_folder_label(t);
        if folder.is_empty() {
            shell_label.to_string()
        } else if folder == "~" {
            format!("{shell_label} — ~")
        } else {
            folder
        }
    } else {
        t.to_string()
    };

    if admin {
        format!("[Адм] {core}")
    } else {
        core
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_title_replaces_shell_exe_paths() {
        assert_eq!(
            format_tab_title(
                r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
                "Windows PowerShell",
                Some(r"C:\Users\Parashok\Documents\Lumen"),
            ),
            "Lumen"
        );
        assert_eq!(
            format_tab_title(
                r"C:\WINDOWS\system32\cmd.exe",
                "Command Prompt",
                Some(r"C:\Windows"),
            ),
            "Windows"
        );
        assert_eq!(
            format_tab_title(
                r"C:\WINDOWS\system32\cmd.exe - ping google.com",
                "Command Prompt",
                Some(r"C:\Windows"),
            ),
            "CMD — ping google.com"
        );
        assert_eq!(
            format_tab_title(
                r"Administrator: C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
                "Windows PowerShell",
                None,
            ),
            "[Адм] PowerShell"
        );
        assert_eq!(
            format_tab_title("npm run dev", "Windows PowerShell", Some(r"C:\app")),
            "npm run dev"
        );
        assert_eq!(
            format_tab_title(r"C:\Projects\my_app", "Windows PowerShell", None),
            "my_app"
        );
    }

    #[test]
    fn terminal_replies_cover_dsr_and_da() {
        assert_eq!(collect_terminal_replies(b"hi\x1b[6n", 4, 12), b"\x1b[4;12R");
        assert_eq!(collect_terminal_replies(b"\x1b[5n", 1, 1), b"\x1b[0n");
        assert_eq!(collect_terminal_replies(b"\x1b[c", 1, 1), b"\x1b[?62;22c");
        assert_eq!(collect_terminal_replies(b"\x1b[>0c", 1, 1), b"\x1b[>0;10;1c");
        assert!(collect_terminal_replies(b"normal text", 1, 1).is_empty());
    }

    #[test]
    fn scanner_never_replays_completed_query_and_handles_splits() {
        let mut s = TerminalQueryScanner::new();
        // Completed query answered once
        assert_eq!(s.feed(b"\x1b[6n", 1, 1), b"\x1b[1;1R");
        // Subsequent normal output must NEVER re-trigger a reply
        assert!(s.feed(b"PS C:\\Users> ", 1, 14).is_empty());
        assert!(s.feed(b"Press any key...", 2, 1).is_empty());
        // Split query across chunk boundaries
        assert!(s.feed(b"abc\x1b", 2, 4).is_empty());
        assert!(s.feed(b"[6", 2, 4).is_empty());
        assert_eq!(s.feed(b"nxyz", 2, 4), b"\x1b[2;4R");
        assert!(s.feed(b"more text", 2, 7).is_empty());
    }

    #[test]
    fn finds_http_urls_on_row() {
        let line: Vec<char> = "Link: https://www.youtube.com/watch?v=abc123.".chars().collect();
        let res = find_url_in_row(&line, 12).expect("should match url");
        assert_eq!(res.0, "https://www.youtube.com/watch?v=abc123");
        assert_eq!(res.1, 6);
        assert!(find_url_in_row(&line, 2).is_none());
    }

    #[test]
    fn selection_handles_reverse_drag() {
        let sel = Selection {
            anchor: GridPos { row: 3, col: 5 },
            cursor: GridPos { row: 1, col: 2 },
        };
        assert!(sel.contains(1, 2));
        assert!(sel.contains(2, 0));
        assert!(sel.contains(3, 5));
        assert!(!sel.contains(1, 1));
        assert!(!sel.contains(3, 6));
    }
}

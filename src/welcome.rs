use std::sync::atomic::{AtomicU64, Ordering};

const ART_COLS: u32 = 38;
const ART_ROWS: u32 = 18;

static LAUNCH_COUNTER: AtomicU64 = AtomicU64::new(0);

const GREETINGS: &[&str] = &[
    "Привет, {user}! Готов снова что-нибудь сломать?",
    "Йоу, {user}! Кофе остывает, код сам себя не напишет!",
    "Салют, {user}! Сегодня точно без багов (наверное)",
    "Добро пожаловать, {user}! Да пребудет с тобой Enter!",
    "Хей, {user}! Вжух — и терминал готов к подвигам!",
    "О, это же {user}! Железо прогрето, погнали!",
    "С возвращением, {user}! Пусть соберётся с первого раза!",
    "Привет, {user}! В этот раз точно последний фикс и спать!",
];

/// Generates a stylish neofetch-style ANSI welcome banner featuring the Lumen cloud logo,
/// a randomized funny greeting, live real-time hardware stats, visual usage bars, and palette swatches.
pub fn build_welcome_banner(shell_name: &str, theme_name: &str) -> Vec<u8> {
    let art_lines = render_icon_ascii();
    let info_lines = build_info_lines(shell_name, theme_name);

    let max_rows = art_lines.len().max(info_lines.len());
    let mut out = String::with_capacity(12288);
    out.push_str("\r\n");

    let empty_art = " ".repeat(ART_COLS as usize);
    for i in 0..max_rows {
        let left = art_lines.get(i).map(|s| s.as_str()).unwrap_or(&empty_art);
        let right = info_lines.get(i).map(|s| s.as_str()).unwrap_or("");
        out.push_str("  ");
        out.push_str(left);
        out.push_str("\x1b[0m   ");
        out.push_str(right);
        out.push_str("\x1b[0m\r\n");
    }
    out.push_str("\r\n");
    out.into_bytes()
}

fn pick_greeting(user: &str) -> String {
    let seq = LAUNCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    // Simple splitmix-style hash so every launch / new tab picks a fresh greeting
    let mut h = nanos ^ (pid.wrapping_mul(0x9E37_79B9_7F4A_7C15)) ^ (seq.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    let idx = (h as usize) % GREETINGS.len();
    GREETINGS[idx].replace("{user}", user)
}

fn usage_bar(percent: f64, width: usize) -> String {
    let pct = percent.clamp(0.0, 100.0);
    let filled = ((pct / 100.0) * width as f64).round() as usize;
    let empty = width.saturating_sub(filled);
    let fill_color = if pct >= 85.0 {
        "\x1b[38;2;243;139;168m" // Catppuccin Red #F38BA8
    } else if pct >= 65.0 {
        "\x1b[38;2;249;226;175m" // Catppuccin Yellow #F9E2AF
    } else {
        "\x1b[38;2;166;227;161m" // Catppuccin Green #A6E3A1
    };
    let track_color = "\x1b[38;2;69;71;90m"; // Surface1 #45475A
    let reset = "\x1b[0m";
    format!(
        "{fill_color}{}{track_color}{}{reset}",
        "━".repeat(filled),
        "─".repeat(empty)
    )
}

fn render_icon_ascii() -> Vec<String> {
    let Ok(img) = image::load_from_memory(crate::APP_ICON_PNG) else {
        return Vec::new();
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();

    // Crop snugly around the cloud logo inside the 256x256 dark squircle
    let crop_x = (w as f32 * 0.10) as u32;
    let crop_y = (h as f32 * 0.10) as u32;
    let crop_w = (w as f32 * 0.80) as u32;
    let crop_h = (h as f32 * 0.80) as u32;

    let mut lines = Vec::with_capacity(ART_ROWS as usize);
    let palette = b".:;+oxc%#@";

    for row in 0..ART_ROWS {
        let mut line = String::with_capacity((ART_COLS as usize) * 22);
        let y0 = crop_y + row * crop_h / ART_ROWS;
        let y1 = (crop_y + (row + 1) * crop_h / ART_ROWS).max(y0 + 1).min(h);

        for col in 0..ART_COLS {
            let x0 = crop_x + col * crop_w / ART_COLS;
            let x1 = (crop_x + (col + 1) * crop_w / ART_COLS).max(x0 + 1).min(w);

            let mut sr = 0u32;
            let mut sg = 0u32;
            let mut sb = 0u32;
            let mut count = 0u32;
            for py in y0..y1 {
                for px in x0..x1 {
                    let p = rgba.get_pixel(px, py);
                    if p[3] > 60 {
                        sr += p[0] as u32;
                        sg += p[1] as u32;
                        sb += p[2] as u32;
                        count += 1;
                    }
                }
            }

            if count == 0 {
                line.push(' ');
                continue;
            }
            let r = (sr / count) as u8;
            let g = (sg / count) as u8;
            let b = (sb / count) as u8;

            let lum = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
            if lum < 64.0 {
                line.push(' ');
                continue;
            }

            let max_c = r.max(g).max(b) as f32;
            let min_c = r.min(g).min(b) as f32;
            let sat = if max_c > 1.0 { (max_c - min_c) / max_c } else { 0.0 };

            let is_glyph = lum > 195.0 && sat < 0.28;
            let ch = if is_glyph {
                'M'
            } else {
                let norm = ((lum - 64.0) / 150.0).clamp(0.0, 1.0);
                let idx = (norm * (palette.len() - 1) as f32).round() as usize;
                palette[idx] as char
            };

            let bold = if is_glyph { "1;" } else { "" };
            line.push_str(&format!("\x1b[{bold}38;2;{r};{g};{b}m{ch}"));
        }
        lines.push(line);
    }

    lines
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

fn pad_visible(s: &str, target_chars: usize) -> String {
    let len = s.chars().count();
    if len >= target_chars {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(target_chars - len))
    }
}

fn build_info_lines(shell_name: &str, theme_name: &str) -> Vec<String> {
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "Parashok".to_string());
    let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows".to_string());
    let threads = std::env::var("NUMBER_OF_PROCESSORS").unwrap_or_default();

    let greeting = pick_greeting(&user);
    let os_info = get_os_string();
    let board_info = get_motherboard_string().unwrap_or_else(|| host.clone());
    let cpu_info = get_cpu_string(&threads);
    let gpu_info = get_gpu_string();
    let display_info = get_display_string();
    let uptime = get_uptime_string();
    let (mem_text, mem_pct) = get_memory_info();
    let disks = get_disks_info();
    let local_time = get_time_string();

    let mauve = "\x1b[1;38;2;203;166;247m";
    let blue = "\x1b[1;38;2;137;180;250m";
    let teal = "\x1b[1;38;2;148;226;213m";
    let peach = "\x1b[1;38;2;250;179;135m";
    let green = "\x1b[1;38;2;166;227;161m";
    let border = "\x1b[38;2;69;71;90m";
    let muted = "\x1b[38;2;127;132;156m";
    let text = "\x1b[38;2;205;214;244m";
    let reset = "\x1b[0m";

    let mut lines: Vec<String> = Vec::with_capacity(20);

    // Fun random greeting banner
    lines.push(format!("{mauve}✦ {green}{greeting}{reset}"));

    // User@Host + subtle top border
    let title_plain = format!(" {user}@{host} · {local_time} ");
    let box_w = 56usize;
    let dash_after = box_w.saturating_sub(title_plain.chars().count() + 3);
    lines.push(format!(
        "{border}╭─{reset} {mauve}{user}{muted}@{blue}{host}{muted} · {text}{local_time}{reset} {border}{}╮{reset}",
        "─".repeat(dash_after)
    ));

    let push_row = |lines: &mut Vec<String>, label_color: &str, label: &str, value: &str, value_plain_len: usize| {
        let key_col = pad_visible(label, 9);
        let used = 2 + 9 + 2 + value_plain_len; // "│ " + key + "  " + value
        let pad = box_w.saturating_sub(used).saturating_sub(1);
        lines.push(format!(
            "{border}│{reset} {label_color}{key_col}{reset}  {value}{}{border}│{reset}",
            " ".repeat(pad)
        ));
    };

    let os_disp = truncate_chars(&os_info, 42);
    push_row(&mut lines, blue, "OS", &format!("{text}{os_disp}{reset}"), os_disp.chars().count());

    let board_disp = truncate_chars(&board_info, 42);
    push_row(&mut lines, blue, "Board", &format!("{text}{board_disp}{reset}"), board_disp.chars().count());

    let cpu_disp = truncate_chars(&cpu_info, 42);
    push_row(&mut lines, teal, "CPU", &format!("{text}{cpu_disp}{reset}"), cpu_disp.chars().count());

    if let Some(gpu) = gpu_info {
        let gpu_disp = truncate_chars(&gpu, 42);
        push_row(&mut lines, teal, "GPU", &format!("{text}{gpu_disp}{reset}"), gpu_disp.chars().count());
    }

    if let Some(disp) = display_info {
        let disp_s = truncate_chars(&disp, 42);
        push_row(&mut lines, peach, "Display", &format!("{text}{disp_s}{reset}"), disp_s.chars().count());
    }

    let mem_bar = usage_bar(mem_pct, 10);
    let mem_val = format!("{text}{mem_text}{reset}  {mem_bar}");
    let mem_len = mem_text.chars().count() + 2 + 10;
    push_row(&mut lines, green, "Memory", &mem_val, mem_len);

    for (drive, dtext, dpct) in disks.into_iter().take(2) {
        let bar = usage_bar(dpct, 10);
        let dval = format!("{text}{dtext}{reset}  {bar}");
        let dlen = dtext.chars().count() + 2 + 10;
        let label = format!("Disk {drive}");
        push_row(&mut lines, green, &label, &dval, dlen);
    }

    let shell_disp = truncate_chars(&format!("{shell_name} · Lumen 0.1.0"), 42);
    push_row(&mut lines, mauve, "Shell", &format!("{text}{shell_disp}{reset}"), shell_disp.chars().count());

    let up_disp = truncate_chars(&format!("{uptime} · {theme_name}"), 42);
    push_row(&mut lines, peach, "Uptime", &format!("{text}{up_disp}{reset}"), up_disp.chars().count());

    lines.push(format!("{border}╰{}╯{reset}", "─".repeat(box_w.saturating_sub(2))));

    // Sleek Catppuccin ANSI color dot swatches
    let mut dots = String::new();
    for i in 0..8 {
        dots.push_str(&format!("\x1b[{}m● ", 30 + i));
    }
    dots.push_str("  ");
    for i in 0..8 {
        dots.push_str(&format!("\x1b[{}m● ", 90 + i));
    }
    dots.push_str(reset);
    lines.push(format!("  {dots}"));

    lines
}

#[cfg(target_os = "windows")]
fn get_time_string() -> String {
    #[repr(C)]
    struct SystemTime {
        w_year: u16,
        w_month: u16,
        w_day_of_week: u16,
        w_day: u16,
        w_hour: u16,
        w_minute: u16,
        w_second: u16,
        w_milliseconds: u16,
    }
    extern "system" {
        fn GetLocalTime(lp_system_time: *mut SystemTime);
    }
    let mut st = SystemTime {
        w_year: 0, w_month: 0, w_day_of_week: 0, w_day: 0,
        w_hour: 0, w_minute: 0, w_second: 0, w_milliseconds: 0,
    };
    unsafe { GetLocalTime(&mut st) };
    format!("{:02}:{:02}", st.w_hour, st.w_minute)
}

#[cfg(not(target_os = "windows"))]
fn get_time_string() -> String {
    "--:--".to_string()
}

#[cfg(target_os = "windows")]
fn get_uptime_string() -> String {
    extern "system" {
        fn GetTickCount64() -> u64;
    }
    let ms = unsafe { GetTickCount64() };
    let total_mins = ms / 60_000;
    let days = total_mins / (60 * 24);
    let hours = (total_mins / 60) % 24;
    let mins = total_mins % 60;
    if days > 0 {
        format!("{days}д {hours}ч {mins}м")
    } else if hours > 0 {
        format!("{hours}ч {mins}м")
    } else {
        format!("{mins}м")
    }
}

#[cfg(not(target_os = "windows"))]
fn get_uptime_string() -> String {
    "—".to_string()
}

#[cfg(target_os = "windows")]
fn get_memory_info() -> (String, f64) {
    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }
    extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut mem = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut mem) };
    if ok != 0 && mem.ull_total_phys > 0 {
        let total_gib = mem.ull_total_phys as f64 / (1024.0 * 1024.0 * 1024.0);
        let used_gib = (mem.ull_total_phys - mem.ull_avail_phys) as f64 / (1024.0 * 1024.0 * 1024.0);
        let pct = mem.dw_memory_load as f64;
        (format!("{used_gib:.1} / {total_gib:.1} GiB ({}%)", mem.dw_memory_load), pct)
    } else {
        ("—".to_string(), 0.0)
    }
}

#[cfg(not(target_os = "windows"))]
fn get_memory_info() -> (String, f64) {
    ("—".to_string(), 0.0)
}

#[cfg(target_os = "windows")]
fn get_disks_info() -> Vec<(String, String, f64)> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(lp_root_path_name: *const u16) -> u32;
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_free_bytes_available: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }
    const DRIVE_FIXED: u32 = 3;

    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u32 {
        if (mask & (1 << i)) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{letter}:\\");
        let root_w: Vec<u16> = OsStr::new(&root).encode_wide().chain(Some(0)).collect();
        if unsafe { GetDriveTypeW(root_w.as_ptr()) } != DRIVE_FIXED {
            continue;
        }
        let mut avail = 0u64;
        let mut total = 0u64;
        let mut free = 0u64;
        let ok = unsafe { GetDiskFreeSpaceExW(root_w.as_ptr(), &mut avail, &mut total, &mut free) };
        if ok != 0 && total > 0 {
            let total_gib = total as f64 / (1024.0 * 1024.0 * 1024.0);
            let used_gib = total.saturating_sub(free) as f64 / (1024.0 * 1024.0 * 1024.0);
            let pct = (used_gib / total_gib * 100.0).clamp(0.0, 100.0);
            out.push((
                format!("{letter}:"),
                format!("{used_gib:.0} / {total_gib:.0} GiB ({pct:.0}%)"),
                pct,
            ));
        }
    }
    out
}

#[cfg(not(target_os = "windows"))]
fn get_disks_info() -> Vec<(String, String, f64)> {
    Vec::new()
}

#[cfg(target_os = "windows")]
fn get_display_string() -> Option<String> {
    #[repr(C)]
    struct DevModeW {
        dm_device_name: [u16; 32],
        dm_spec_version: u16,
        dm_driver_version: u16,
        dm_size: u16,
        dm_driver_extra: u16,
        dm_fields: u32,
        dm_union: [u8; 16],
        dm_color: i16,
        dm_duplex: i16,
        dm_y_resolution: i16,
        dm_tt_option: i16,
        dm_collate: i16,
        dm_form_name: [u16; 32],
        dm_log_pixels: u16,
        dm_bits_per_pel: u32,
        dm_pels_width: u32,
        dm_pels_height: u32,
        dm_display_flags: u32,
        dm_display_frequency: u32,
        dm_icm_method: u32,
        dm_icm_intent: u32,
        dm_media_type: u32,
        dm_dither_type: u32,
        dm_reserved1: u32,
        dm_reserved2: u32,
        dm_panning_width: u32,
        dm_panning_height: u32,
    }
    extern "system" {
        fn EnumDisplaySettingsW(lpsz_device_name: *const u16, i_mode_num: u32, lp_dev_mode: *mut DevModeW) -> i32;
    }
    const ENUM_CURRENT_SETTINGS: u32 = u32::MAX;

    let mut dm: DevModeW = unsafe { std::mem::zeroed() };
    dm.dm_size = std::mem::size_of::<DevModeW>() as u16;
    let ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut dm) };
    if ok != 0 && dm.dm_pels_width > 0 && dm.dm_pels_height > 0 {
        if dm.dm_display_frequency > 0 {
            Some(format!("{}×{} @ {} Hz", dm.dm_pels_width, dm.dm_pels_height, dm.dm_display_frequency))
        } else {
            Some(format!("{}×{}", dm.dm_pels_width, dm.dm_pels_height))
        }
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
fn get_display_string() -> Option<String> {
    None
}

#[cfg(target_os = "windows")]
fn read_hklm_string(subkey: &str, value_name: &str) -> Option<String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut u8,
            pcb_data: *mut u32,
        ) -> i32;
    }
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;

    let sub_w: Vec<u16> = OsStr::new(subkey).encode_wide().chain(Some(0)).collect();
    let val_w: Vec<u16> = OsStr::new(value_name).encode_wide().chain(Some(0)).collect();
    let mut buf = vec![0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    let res = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sub_w.as_ptr(),
            val_w.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut u8,
            &mut size,
        )
    };
    if res != 0 {
        return None;
    }
    let u16_len = (size as usize) / 2;
    let end = buf[..u16_len.min(buf.len())].iter().position(|&c| c == 0).unwrap_or(u16_len.min(buf.len()));
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

#[cfg(target_os = "windows")]
fn read_hklm_u64(subkey: &str, value_name: &str) -> Option<u64> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut u8,
            pcb_data: *mut u32,
        ) -> i32;
    }
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const RRF_RT_REG_QWORD: u32 = 0x0000_0040;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

    let sub_w: Vec<u16> = OsStr::new(subkey).encode_wide().chain(Some(0)).collect();
    let val_w: Vec<u16> = OsStr::new(value_name).encode_wide().chain(Some(0)).collect();
    let mut val = 0u64;
    let mut size = 8u32;
    let res = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sub_w.as_ptr(),
            val_w.as_ptr(),
            RRF_RT_REG_QWORD | RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut val as *mut u64 as *mut u8,
            &mut size,
        )
    };
    if res == 0 { Some(val) } else { None }
}

#[cfg(target_os = "windows")]
fn get_motherboard_string() -> Option<String> {
    let key = r"HARDWARE\DESCRIPTION\System\BIOS";
    let mut maker = read_hklm_string(key, "BaseBoardManufacturer").unwrap_or_default();
    let product = read_hklm_string(key, "BaseBoardProduct").unwrap_or_default();
    for suffix in [" Technology Co., Ltd.", " Co., Ltd.", " Corporation", " Inc.", " ASUSTeK COMPUTER INC."] {
        maker = maker.replace(suffix, "");
    }
    maker = maker.replace("ASUSTeK COMPUTER", "ASUS").trim().to_string();
    let combined = format!("{maker} {product}").trim().to_string();
    if combined.is_empty() { None } else { Some(combined) }
}

#[cfg(not(target_os = "windows"))]
fn get_motherboard_string() -> Option<String> {
    None
}

#[cfg(target_os = "windows")]
fn get_gpu_string() -> Option<String> {
    let base = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    for idx in 0..4u32 {
        let sub = format!(r"{base}\{idx:04}");
        if let Some(name) = read_hklm_string(&sub, "DriverDesc") {
            if let Some(bytes) = read_hklm_u64(&sub, "HardwareInformation.qwMemorySize") {
                let gib = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                if gib >= 0.5 {
                    return Some(format!("{name} ({gib:.0} GiB)"));
                }
            }
            return Some(name);
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn get_gpu_string() -> Option<String> {
    None
}

#[cfg(target_os = "windows")]
fn get_os_string() -> String {
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = read_hklm_string(key, "CurrentBuildNumber").unwrap_or_default();
    let display = read_hklm_string(key, "DisplayVersion").unwrap_or_default();
    let mut product = read_hklm_string(key, "ProductName").unwrap_or_else(|| "Windows".to_string());
    if let Ok(bnum) = build.parse::<u32>() {
        if bnum >= 22000 {
            product = product.replace("Windows 10", "Windows 11");
        }
    }
    product = product
        .replace("Enterprise LTSC 2024", "LTSC 2024")
        .replace("Professional", "Pro");
    let ver_part = match (display.is_empty(), build.is_empty()) {
        (false, false) => format!(" {display} ({build})"),
        (true, false) => format!(" ({build})"),
        (false, true) => format!(" {display}"),
        (true, true) => String::new(),
    };
    format!("{product}{ver_part}")
}

#[cfg(not(target_os = "windows"))]
fn get_os_string() -> String {
    "Windows".to_string()
}

#[cfg(target_os = "windows")]
fn get_cpu_string(threads: &str) -> String {
    let key = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    let mut name = read_hklm_string(key, "ProcessorNameString")
        .unwrap_or_else(|| std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "CPU".to_string()));
    while name.contains("  ") {
        name = name.replace("  ", " ");
    }
    name = name.replace(" 6-Core Processor", "").replace(" 8-Core Processor", "").replace(" 12-Core Processor", "");
    let mhz = read_hklm_u64(key, "~MHz");
    match (mhz, threads.is_empty()) {
        (Some(m), false) => format!("{name} ({threads}T @ {:.2} GHz)", m as f64 / 1000.0),
        (None, false) => format!("{name} ({threads}T)"),
        _ => name,
    }
}

#[cfg(not(target_os = "windows"))]
fn get_cpu_string(_threads: &str) -> String {
    "CPU".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_at_least_seven_greetings_and_formats_user() {
        assert!(GREETINGS.len() >= 7);
        let g = pick_greeting("Parashok");
        assert!(g.contains("Parashok"));
        assert!(!g.contains("{user}"));
    }

    #[test]
    fn usage_bar_clamps_properly() {
        assert!(usage_bar(-5.0, 10).contains("──────────"));
        assert!(usage_bar(150.0, 10).contains("━━━━━━━━━━"));
    }
}

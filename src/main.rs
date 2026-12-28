#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod input;
mod renderer;
mod shell;
mod terminal;
mod theme;
mod welcome;

use app::LumenApp;
use egui::{FontData, FontDefinitions, FontFamily, IconData, ViewportBuilder};
use std::sync::Arc;

fn load_system_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Monospace priority: Cascadia Mono -> JetBrains Mono -> Consolas
    let mono_candidates = [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\CascadiaCode.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ];
    let mut loaded_mono = false;
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "win_mono".to_owned());
            loaded_mono = true;
            break;
        }
    }

    // Proportional UI font: Segoe UI Variable / Segoe UI (great Cyrillic support)
    let ui_candidates = [
        r"C:\Windows\Fonts\SegUIVar.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    for path in ui_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "win_ui".to_owned());
            break;
        }
    }

    // Symbol fallback (arrows, box drawing, geometric icons)
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisym.ttf") {
        fonts
            .font_data
            .insert("win_sym".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("win_sym".to_owned());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("win_sym".to_owned());
    }

    if !loaded_mono {
        // Keep egui's bundled monospace fallback
    }

    ctx.set_fonts(fonts);
}

pub const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

fn generate_app_icon() -> IconData {
    let img = image::load_from_memory(APP_ICON_PNG)
        .expect("embedded assets/icon.png must be a valid PNG")
        .to_rgba8();
    let (width, height) = img.dimensions();
    IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}

struct LaunchOptions {
    initial_cwd: Option<String>,
    launch_override: Option<(String, Vec<String>, Option<String>)>,
}

fn build_file_launch(file_path: &std::path::Path) -> (Option<String>, Option<(String, Vec<String>, Option<String>)>) {
    let cwd = file_path.parent().map(|p| p.to_string_lossy().into_owned());
    let file_str = file_path.to_string_lossy().into_owned();
    let label = file_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let ext = file_path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    let override_cmd = match ext.as_str() {
        "bat" | "cmd" => {
            let cmd_path = std::env::var("COMSPEC")
                .unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".to_string());
            (cmd_path, vec!["/K".to_string(), file_str], label)
        }
        "ps1" => {
            let ps_path = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".to_string();
            (
                ps_path,
                vec![
                    "-NoLogo".to_string(),
                    "-NoExit".to_string(),
                    "-ExecutionPolicy".to_string(),
                    "Bypass".to_string(),
                    "-File".to_string(),
                    file_str,
                ],
                label,
            )
        }
        "py" => {
            let cmd_path = std::env::var("COMSPEC")
                .unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".to_string());
            (cmd_path, vec!["/K".to_string(), "python".to_string(), file_str], label)
        }
        _ => {
            let cmd_path = std::env::var("COMSPEC")
                .unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".to_string());
            (cmd_path, vec!["/K".to_string(), file_str], label)
        }
    };

    (cwd, Some(override_cmd))
}

fn parse_launch_options() -> LaunchOptions {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--cwd" || a == "-d" {
            if let Some(dir) = args.get(i + 1) {
                let trimmed = dir.trim().trim_end_matches('"');
                let p = if trimmed.len() == 2 && trimmed.ends_with(':') {
                    format!("{trimmed}\\")
                } else {
                    trimmed.to_string()
                };
                if std::path::Path::new(&p).is_dir() {
                    return LaunchOptions {
                        initial_cwd: Some(p),
                        launch_override: None,
                    };
                }
            }
            i += 2;
            continue;
        }
        if !a.starts_with('-') {
            let trimmed = a.trim().trim_end_matches('"');
            let p = if trimmed.len() == 2 && trimmed.ends_with(':') {
                format!("{trimmed}\\")
            } else {
                trimmed.to_string()
            };
            let path = std::path::Path::new(&p);
            if path.is_dir() {
                return LaunchOptions {
                    initial_cwd: Some(p),
                    launch_override: None,
                };
            } else if path.is_file() {
                let (cwd, ov) = build_file_launch(path);
                return LaunchOptions {
                    initial_cwd: cwd,
                    launch_override: ov,
                };
            }
        }
        i += 1;
    }
    LaunchOptions {
        initial_cwd: None,
        launch_override: None,
    }
}

fn main() -> eframe::Result {
    let opts = parse_launch_options();

    let viewport = ViewportBuilder::default()
        .with_title("Lumen")
        .with_inner_size([1080.0, 660.0])
        .with_min_inner_size([520.0, 320.0])
        .with_decorations(false)
        .with_resizable(true)
        .with_drag_and_drop(true)
        .with_icon(Arc::new(generate_app_icon()));

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "Lumen",
        options,
        Box::new(move |cc| {
            load_system_fonts(&cc.egui_ctx);
            Ok(Box::new(LumenApp::new(cc, opts.initial_cwd, opts.launch_override)))
        }),
    )
}

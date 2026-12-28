use egui::Color32;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct ShellProfile {
    pub name: &'static str,
    pub short_badge: &'static str,
    pub badge_color: Color32,
    pub program: String,
    pub args: Vec<String>,
}

fn find_in_path(exe_name: &str) -> Option<String> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe_name);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    None
}

pub fn detect_shells() -> Vec<ShellProfile> {
    let mut shells = Vec::new();

    // 1. Windows PowerShell — default shell
    let ps_path = find_in_path("powershell.exe")
        .unwrap_or_else(|| r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".to_string());
    shells.push(ShellProfile {
        name: "Windows PowerShell",
        short_badge: "PS",
        badge_color: Color32::from_rgb(89, 158, 255),
        program: ps_path,
        args: vec!["-NoLogo".to_string()],
    });

    // 2. PowerShell 7 (pwsh) if installed
    if let Some(pwsh) = find_in_path("pwsh.exe") {
        shells.push(ShellProfile {
            name: "PowerShell 7",
            short_badge: "7",
            badge_color: Color32::from_rgb(122, 162, 247),
            program: pwsh,
            args: vec!["-NoLogo".to_string()],
        });
    }

    // 3. Command Prompt (cmd.exe)
    let cmd_path = std::env::var("COMSPEC")
        .ok()
        .filter(|p| Path::new(p).is_file())
        .unwrap_or_else(|| r"C:\Windows\System32\cmd.exe".to_string());
    shells.push(ShellProfile {
        name: "Command Prompt",
        short_badge: ">_",
        badge_color: Color32::from_rgb(166, 227, 161),
        program: cmd_path,
        args: Vec::new(),
    });

    // 4. Git Bash if installed
    let git_bash_candidates = [
        r"C:\Program Files\Git\bin\bash.exe",
        r"C:\Program Files (x86)\Git\bin\bash.exe",
    ];
    for candidate in git_bash_candidates {
        if Path::new(candidate).is_file() {
            shells.push(ShellProfile {
                name: "Git Bash",
                short_badge: "SH",
                badge_color: Color32::from_rgb(249, 170, 99),
                program: candidate.to_string(),
                args: vec!["-i".to_string(), "-l".to_string()],
            });
            break;
        }
    }

    // 5. WSL if available
    if let Some(wsl) = find_in_path("wsl.exe") {
        shells.push(ShellProfile {
            name: "WSL",
            short_badge: "LX",
            badge_color: Color32::from_rgb(243, 139, 168),
            program: wsl,
            args: Vec::new(),
        });
    }

    shells
}

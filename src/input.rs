use egui::{Key, Modifiers};

pub fn xterm_modifier_code(m: Modifiers) -> Option<u8> {
    let mut code = 1u8;
    if m.shift {
        code += 1;
    }
    if m.alt {
        code += 2;
    }
    if m.ctrl {
        code += 4;
    }
    if code > 1 {
        Some(code)
    } else {
        None
    }
}

pub fn encode_key(key: Key, modifiers: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    // Ctrl+<letter> control codes
    if modifiers.ctrl && !modifiers.alt && !modifiers.shift {
        if let Some(b) = ctrl_key_byte(key) {
            return Some(vec![b]);
        }
    }

    // Alt+<letter> handled via Event::Text usually, or fallback here
    let mod_code = xterm_modifier_code(modifiers);

    let seq: Vec<u8> = match key {
        Key::Enter => {
            if modifiers.alt {
                b"\x1b\r".to_vec()
            } else {
                b"\r".to_vec()
            }
        }
        Key::Backspace => {
            if modifiers.alt {
                b"\x1b\x7f".to_vec()
            } else if modifiers.ctrl {
                b"\x08".to_vec()
            } else {
                b"\x7f".to_vec()
            }
        }
        Key::Tab => {
            if modifiers.shift {
                b"\x1b[Z".to_vec()
            } else {
                b"\t".to_vec()
            }
        }
        Key::Escape => b"\x1b".to_vec(),
        Key::ArrowUp => arrow_seq(b'A', mod_code, app_cursor),
        Key::ArrowDown => arrow_seq(b'B', mod_code, app_cursor),
        Key::ArrowRight => arrow_seq(b'C', mod_code, app_cursor),
        Key::ArrowLeft => arrow_seq(b'D', mod_code, app_cursor),
        Key::Home => match mod_code {
            Some(c) => format!("\x1b[1;{c}H").into_bytes(),
            None if app_cursor => b"\x1bOH".to_vec(),
            None => b"\x1b[H".to_vec(),
        },
        Key::End => match mod_code {
            Some(c) => format!("\x1b[1;{c}F").into_bytes(),
            None if app_cursor => b"\x1bOF".to_vec(),
            None => b"\x1b[F".to_vec(),
        },
        Key::Insert => csi_tilde(2, mod_code),
        Key::Delete => csi_tilde(3, mod_code),
        Key::PageUp => csi_tilde(5, mod_code),
        Key::PageDown => csi_tilde(6, mod_code),
        Key::F1 => fn_ss3_or_csi(b'P', mod_code),
        Key::F2 => fn_ss3_or_csi(b'Q', mod_code),
        Key::F3 => fn_ss3_or_csi(b'R', mod_code),
        Key::F4 => fn_ss3_or_csi(b'S', mod_code),
        Key::F5 => csi_tilde(15, mod_code),
        Key::F6 => csi_tilde(17, mod_code),
        Key::F7 => csi_tilde(18, mod_code),
        Key::F8 => csi_tilde(19, mod_code),
        Key::F9 => csi_tilde(20, mod_code),
        Key::F10 => csi_tilde(21, mod_code),
        Key::F11 => csi_tilde(23, mod_code),
        Key::F12 => csi_tilde(24, mod_code),
        Key::Space if modifiers.ctrl => vec![0x00],
        _ => return None,
    };

    Some(seq)
}

fn arrow_seq(final_byte: u8, mod_code: Option<u8>, app_cursor: bool) -> Vec<u8> {
    match mod_code {
        Some(c) => format!("\x1b[1;{c}{}", final_byte as char).into_bytes(),
        None if app_cursor => vec![0x1b, b'O', final_byte],
        None => vec![0x1b, b'[', final_byte],
    }
}

fn csi_tilde(num: u8, mod_code: Option<u8>) -> Vec<u8> {
    match mod_code {
        Some(c) => format!("\x1b[{num};{c}~").into_bytes(),
        None => format!("\x1b[{num}~").into_bytes(),
    }
}

fn fn_ss3_or_csi(final_byte: u8, mod_code: Option<u8>) -> Vec<u8> {
    match mod_code {
        Some(c) => format!("\x1b[1;{c}{}", final_byte as char).into_bytes(),
        None => vec![0x1b, b'O', final_byte],
    }
}

fn ctrl_key_byte(key: Key) -> Option<u8> {
    let b = match key {
        Key::A => 0x01,
        Key::B => 0x02,
        Key::C => 0x03,
        Key::D => 0x04,
        Key::E => 0x05,
        Key::F => 0x06,
        Key::G => 0x07,
        Key::H => 0x08,
        Key::I => 0x09,
        Key::J => 0x0A,
        Key::K => 0x0B,
        Key::L => 0x0C,
        Key::M => 0x0D,
        Key::N => 0x0E,
        Key::O => 0x0F,
        Key::P => 0x10,
        Key::Q => 0x11,
        Key::R => 0x12,
        Key::S => 0x13,
        Key::T => 0x14,
        Key::U => 0x15,
        Key::V => 0x16,
        Key::W => 0x17,
        Key::X => 0x18,
        Key::Y => 0x19,
        Key::Z => 0x1A,
        Key::OpenBracket => 0x1B,
        Key::Backslash => 0x1C,
        Key::CloseBracket => 0x1D,
        _ => return None,
    };
    Some(b)
}

use serde_json::Value;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, VkKeyScanW, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE,
    KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

const WHEEL_DELTA: i32 = 120;

fn send_mouse(dx: i32, dy: i32, mouse_data: u32, flags: u32) {
    unsafe {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: mouse_data,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

fn send_key_vk(vk: u16, is_up: bool) {
    unsafe {
        let scan = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16;
        let flags = if is_up { KEYEVENTF_KEYUP } else { 0 };
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

fn send_unicode_char(ch: u16, is_up: bool) {
    unsafe {
        let flags = KEYEVENTF_UNICODE | if is_up { KEYEVENTF_KEYUP } else { 0 };
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: ch,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

fn norm_to_abs(x: f64, y: f64) -> (i32, i32) {
    unsafe {
        let _w = GetSystemMetrics(SM_CXSCREEN).max(1);
        let _h = GetSystemMetrics(SM_CYSCREEN).max(1);
        let nx = x.clamp(0.0, 1.0);
        let ny = y.clamp(0.0, 1.0);
        ((nx * 65535.0) as i32, (ny * 65535.0) as i32)
    }
}

fn js_code_to_vk(code: &str) -> u16 {
    match code {
        "Backspace" => 0x08,
        "Tab" => 0x09,
        "Enter" | "NumpadEnter" => 0x0D,
        "ShiftLeft" | "ShiftRight" => 0x10,
        "ControlLeft" | "ControlRight" => 0x11,
        "AltLeft" | "AltRight" => 0x12,
        "Pause" => 0x13,
        "CapsLock" => 0x14,
        "Escape" => 0x1B,
        "Space" => 0x20,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "End" => 0x23,
        "Home" => 0x24,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "PrintScreen" => 0x2C,
        "Insert" => 0x2D,
        "Delete" => 0x2E,
        "MetaLeft" => 0x5B,
        "MetaRight" => 0x5C,
        "ContextMenu" => 0x5D,
        "F1" => 0x70,
        "F2" => 0x71,
        "F3" => 0x72,
        "F4" => 0x73,
        "F5" => 0x74,
        "F6" => 0x75,
        "F7" => 0x76,
        "F8" => 0x77,
        "F9" => 0x78,
        "F10" => 0x79,
        "F11" => 0x7A,
        "F12" => 0x7B,
        "Semicolon" => 0xBA,
        "Equal" => 0xBB,
        "Comma" => 0xBC,
        "Minus" => 0xBD,
        "Period" => 0xBE,
        "Slash" => 0xBF,
        "Backquote" => 0xC0,
        "BracketLeft" => 0xDB,
        "Backslash" => 0xDC,
        "BracketRight" => 0xDD,
        "Quote" => 0xDE,
        c if c.starts_with("Key") && c.len() == 4 => {
            c.as_bytes()[3].to_ascii_uppercase() as u16
        }
        c if c.starts_with("Digit") && c.len() == 6 => c.as_bytes()[5] as u16,
        _ => 0,
    }
}

pub fn handle_input_message(msg: &Value, allow_mouse: bool, allow_keyboard: bool) {
    let msg_type = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match msg_type {
        "mousemove" if allow_mouse => {
            let x = msg.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let y = msg.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let (dx, dy) = norm_to_abs(x, y);
            send_mouse(dx, dy, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
        }
        "mousedown" | "mouseup" if allow_mouse => {
            let is_down = msg_type == "mousedown";
            if let (Some(x), Some(y)) = (
                msg.get("x").and_then(|v| v.as_f64()),
                msg.get("y").and_then(|v| v.as_f64()),
            ) {
                let (dx, dy) = norm_to_abs(x, y);
                send_mouse(dx, dy, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
            }
            let btn = msg.get("button").and_then(|v| v.as_i64()).unwrap_or(0);
            let flag = match (btn, is_down) {
                (0, true) => MOUSEEVENTF_LEFTDOWN,
                (0, false) => MOUSEEVENTF_LEFTUP,
                (1, true) => MOUSEEVENTF_MIDDLEDOWN,
                (1, false) => MOUSEEVENTF_MIDDLEUP,
                (2, true) => MOUSEEVENTF_RIGHTDOWN,
                (2, false) => MOUSEEVENTF_RIGHTUP,
                _ => return,
            };
            send_mouse(0, 0, 0, flag);
        }
        "wheel" if allow_mouse => {
            let dy = msg.get("deltaY").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let dx = msg.get("deltaX").and_then(|v| v.as_f64()).unwrap_or(0.0);
            if dy != 0.0 {
                let ticks = if dy.abs() >= 50.0 {
                    -((dy / 100.0 * WHEEL_DELTA as f64) as i32)
                } else if dy > 0.0 {
                    -WHEEL_DELTA
                } else {
                    WHEEL_DELTA
                };
                send_mouse(0, 0, ticks as u32, MOUSEEVENTF_WHEEL);
            }
            if dx != 0.0 {
                let ticks = (dx / 100.0 * WHEEL_DELTA as f64) as i32;
                send_mouse(0, 0, ticks as u32, MOUSEEVENTF_HWHEEL);
            }
        }
        "keydown" | "keyup" if allow_keyboard => {
            let is_up = msg_type == "keyup";
            let code = msg.get("code").and_then(|v| v.as_str()).unwrap_or("");
            let key = msg.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let mut vk = js_code_to_vk(code);
            if vk == 0 && key.chars().count() == 1 {
                let ch = key.chars().next().unwrap();
                unsafe {
                    let scan_res = VkKeyScanW(ch as u16);
                    if scan_res != -1 {
                        vk = (scan_res & 0xFF) as u16;
                    }
                }
            }
            if vk != 0 {
                send_key_vk(vk, is_up);
            } else if key.chars().count() == 1 {
                let ch = key.chars().next().unwrap();
                send_unicode_char(ch as u16, is_up);
            }
        }
        _ => {}
    }
}

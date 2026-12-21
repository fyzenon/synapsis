//! Macro model and timeline math. Live injection lives in the driver layer and
//! is only called when the user explicitly arms live writes.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum MacroButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

impl MacroButton {
    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "Left button",
            Self::Right => "Right button",
            Self::Middle => "Middle button",
            Self::Back => "Back button",
            Self::Forward => "Forward button",
        }
    }

    pub fn all() -> [MacroButton; 5] {
        [Self::Left, Self::Right, Self::Middle, Self::Back, Self::Forward]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum MacroEventKind {
    KeyTap(String),
    KeyDown(String),
    KeyUp(String),
    MouseClick(MacroButton),
    MouseDown(MacroButton),
    MouseUp(MacroButton),
    MouseMove(i32, i32),
    Scroll(i32),
    Delay,
    Text(String),
}

impl MacroEventKind {
    pub fn label(&self) -> String {
        match self {
            Self::KeyTap(k) => format!("Tap {k}"),
            Self::KeyDown(k) => format!("{k} down"),
            Self::KeyUp(k) => format!("{k} up"),
            Self::MouseClick(b) => format!("{} click", b.label()),
            Self::MouseDown(b) => format!("{} down", b.label()),
            Self::MouseUp(b) => format!("{} up", b.label()),
            Self::MouseMove(x, y) => format!("Move mouse {x:+}, {y:+}"),
            Self::Scroll(d) => format!("Scroll {d:+}"),
            Self::Delay => "Delay".into(),
            Self::Text(t) => format!("Type \"{t}\""),
        }
    }

    pub fn short_kind(&self) -> &'static str {
        match self {
            Self::KeyTap(_) => "KEY TAP",
            Self::KeyDown(_) => "KEY DOWN",
            Self::KeyUp(_) => "KEY UP",
            Self::MouseClick(_) => "MOUSE CLICK",
            Self::MouseDown(_) => "MOUSE DOWN",
            Self::MouseUp(_) => "MOUSE UP",
            Self::MouseMove(_, _) => "MOUSE MOVE",
            Self::Scroll(_) => "SCROLL",
            Self::Delay => "DELAY",
            Self::Text(_) => "TEXT",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MacroEvent {
    /// Delay before the event, in milliseconds.
    pub delay_ms: u32,
    pub kind: MacroEventKind,
}

impl MacroEvent {
    pub fn new(delay_ms: u32, kind: MacroEventKind) -> Self {
        Self { delay_ms, kind }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum RepeatMode {
    PlayOnce,
    RepeatCount,
    HoldToRepeat,
    Toggle,
}

impl RepeatMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::PlayOnce => "Play once",
            Self::RepeatCount => "Repeat N times",
            Self::HoldToRepeat => "Hold to repeat",
            Self::Toggle => "Toggle on / off",
        }
    }

    /// Modes that work in this build without a hardware button binding. HoldToRepeat and
    /// Toggle need a physical trigger to hold or toggle, which this build does not have, so
    /// they are not offered. Older saved values are moved to RepeatCount by the editor.
    pub fn all() -> [RepeatMode; 2] {
        [Self::PlayOnce, Self::RepeatCount]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MacroDef {
    pub id: String,
    pub name: String,
    pub description: String,
    pub events: Vec<MacroEvent>,
    pub repeat: RepeatMode,
    pub repeat_count: u32,
    pub assigned_to: String,
    pub color: [u8; 3],
}

impl Default for MacroDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "New Macro".into(),
            description: String::new(),
            events: Vec::new(),
            repeat: RepeatMode::PlayOnce,
            repeat_count: 2,
            assigned_to: String::new(),
            color: [68, 240, 138],
        }
    }
}

impl MacroDef {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn duration_ms(&self) -> u32 {
        self.events.iter().map(|e| e.delay_ms).sum()
    }

    pub fn active_event(&self, elapsed_ms: u32) -> Option<usize> {
        let mut t = 0u32;
        for (i, ev) in self.events.iter().enumerate() {
            t = t.saturating_add(ev.delay_ms);
            if elapsed_ms < t {
                return Some(i);
            }
        }
        None
    }

    pub fn summary(&self) -> String {
        format!("{} steps · {:.1}s", self.events.len(), self.duration_ms() as f32 / 1000.0)
    }
}

pub fn format_ms(ms: u32) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else {
        format!("{:.2} s", ms as f32 / 1000.0)
    }
}

/// Keys offered by the macro editor and recorder.
pub const MACRO_KEYS: &[&str] = &[
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S",
    "T", "U", "V", "W", "X", "Y", "Z", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "Space",
    "Enter", "Escape", "Tab", "Backspace", "Delete", "Insert", "Home", "End", "PageUp", "PageDown",
    "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "F1", "F2", "F3", "F4", "F5", "F6", "F7",
    "F8", "F9", "F10", "F11", "F12", "LeftShift", "RightShift", "LeftCtrl", "RightCtrl", "LeftAlt",
    "RightAlt", "LeftMeta", "CapsLock",
];

pub fn normalize_key_name(name: &str) -> Option<String> {
    let raw = name.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    let mapped = match lower.as_str() {
        "space" | " " => "Space",
        "enter" | "return" => "Enter",
        "escape" | "esc" => "Escape",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "delete" | "del" => "Delete",
        "insert" | "ins" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" | "page up" => "PageUp",
        "pagedown" | "page down" => "PageDown",
        "arrowup" | "up" | "uparrow" => "ArrowUp",
        "arrowdown" | "down" | "downarrow" => "ArrowDown",
        "arrowleft" | "left" | "leftarrow" => "ArrowLeft",
        "arrowright" | "right" | "rightarrow" => "ArrowRight",
        "leftshift" | "shift" => "LeftShift",
        "rightshift" => "RightShift",
        "leftctrl" | "ctrl" | "control" => "LeftCtrl",
        "rightctrl" => "RightCtrl",
        "leftalt" | "alt" => "LeftAlt",
        "rightalt" | "altgr" => "RightAlt",
        "leftmeta" | "meta" | "win" | "super" | "cmd" => "LeftMeta",
        "capslock" | "caps" => "CapsLock",
        "minus" | "-" => "Minus",
        "plus" | "=" | "equals" => "Equals",
        "comma" | "," => "Comma",
        "period" | "." => "Period",
        "slash" | "/" => "Slash",
        "backslash" | "\\" => "Backslash",
        "semicolon" | ";" => "Semicolon",
        "quote" | "'" => "Quote",
        "bracketleft" | "[" => "BracketLeft",
        "bracketright" | "]" => "BracketRight",
        _ => {
            if raw.len() == 1 {
                let ch = raw.chars().next().unwrap();
                if ch.is_ascii_alphanumeric() {
                    // Return a canonical static name by searching.
                    return MACRO_KEYS
                        .iter()
                        .find(|k| k.eq_ignore_ascii_case(raw))
                        .map(|k| (*k).to_string());
                }
                match ch {
                    '-' => return Some("Minus".into()),
                    '=' => return Some("Equals".into()),
                    ',' => return Some("Comma".into()),
                    '.' => return Some("Period".into()),
                    '/' => return Some("Slash".into()),
                    '\\' => return Some("Backslash".into()),
                    ';' => return Some("Semicolon".into()),
                    '\'' => return Some("Quote".into()),
                    '[' => return Some("BracketLeft".into()),
                    ']' => return Some("BracketRight".into()),
                    _ => return None,
                }
            }
            let fkey = raw.strip_prefix('F').or_else(|| raw.strip_prefix('f'));
            if let Some(n) = fkey {
                if let Ok(num) = n.parse::<u8>() {
                    if (1..=24).contains(&num) {
                        return Some(format!("F{num}"));
                    }
                }
            }
            return None;
        }
    };
    Some(mapped.to_string())
}

/// USB HID keyboard usage for a named key (used by key remap actions).
pub fn hid_usage_for_key(name: &str) -> Option<u8> {
    let n = normalize_key_name(name)?;
    let usage = match n.as_str() {
        "A" => 0x04, "B" => 0x05, "C" => 0x06, "D" => 0x07, "E" => 0x08, "F" => 0x09,
        "G" => 0x0A, "H" => 0x0B, "I" => 0x0C, "J" => 0x0D, "K" => 0x0E, "L" => 0x0F,
        "M" => 0x10, "N" => 0x11, "O" => 0x12, "P" => 0x13, "Q" => 0x14, "R" => 0x15,
        "S" => 0x16, "T" => 0x17, "U" => 0x18, "V" => 0x19, "W" => 0x1A, "X" => 0x1B,
        "Y" => 0x1C, "Z" => 0x1D,
        "1" => 0x1E, "2" => 0x1F, "3" => 0x20, "4" => 0x21, "5" => 0x22, "6" => 0x23,
        "7" => 0x24, "8" => 0x25, "9" => 0x26, "0" => 0x27,
        "Enter" => 0x28, "Escape" => 0x29, "Backspace" => 0x2A, "Tab" => 0x2B, "Space" => 0x2C,
        "Minus" => 0x2D, "Equals" => 0x2E, "BracketLeft" => 0x2F, "BracketRight" => 0x30,
        "Backslash" => 0x31, "Semicolon" => 0x33, "Quote" => 0x34, "Comma" => 0x36,
        "Period" => 0x37, "Slash" => 0x38, "CapsLock" => 0x39, "Insert" => 0x49, "Home" => 0x4A,
        "PageUp" => 0x4B, "Delete" => 0x4C, "End" => 0x4D, "PageDown" => 0x4E,
        "ArrowRight" => 0x4F, "ArrowLeft" => 0x50, "ArrowDown" => 0x51, "ArrowUp" => 0x52,
        "LeftCtrl" => 0xE0, "LeftShift" => 0xE1, "LeftAlt" => 0xE2, "LeftMeta" => 0xE3,
        "RightCtrl" => 0xE4, "RightShift" => 0xE5, "RightAlt" => 0xE6,
        other => {
            if let Some(rest) = other.strip_prefix('F') {
                let num: u8 = rest.parse().ok()?;
                if (1..=12).contains(&num) {
                    0x3A + (num - 1)
                } else if (13..=24).contains(&num) {
                    0x68 + (num - 13)
                } else {
                    return None;
                }
            } else {
                return None;
            }
        }
    };
    Some(usage)
}

/// Parse a chord such as "Ctrl+Shift+C" into modifiers and a HID usage.
pub fn parse_keystroke(chord: &str) -> Option<(u8, u8)> {
    let mut mods = 0u8;
    let mut key: Option<&str> = None;
    for raw in chord.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match raw.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= 0x01,
            "shift" => mods |= 0x02,
            "alt" => mods |= 0x04,
            "meta" | "win" | "cmd" | "super" => mods |= 0x08,
            _ => key = Some(raw),
        }
    }
    let key = key?;
    Some((mods, hid_usage_for_key(key)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_timeline_and_duration() {
        let mut m = MacroDef::new("m1", "Test");
        m.events.push(MacroEvent::new(100, MacroEventKind::KeyTap("A".into())));
        m.events.push(MacroEvent::new(250, MacroEventKind::Delay));
        m.events.push(MacroEvent::new(50, MacroEventKind::KeyTap("B".into())));
        assert_eq!(m.duration_ms(), 400);
        assert_eq!(m.active_event(0), Some(0));
        assert_eq!(m.active_event(150), Some(1));
        assert_eq!(m.active_event(360), Some(2));
        assert_eq!(m.active_event(400), None);
    }

    #[test]
    fn key_normalization_and_chords() {
        assert_eq!(normalize_key_name("esc").as_deref(), Some("Escape"));
        assert_eq!(normalize_key_name("a").as_deref(), Some("A"));
        assert_eq!(normalize_key_name("F12").as_deref(), Some("F12"));
        assert_eq!(normalize_key_name("f13").as_deref(), Some("F13"));
        assert_eq!(normalize_key_name("nonsense-key-name"), None);
        assert_eq!(parse_keystroke("Ctrl+Shift+C"), Some((0x03, 0x06)));
        assert_eq!(parse_keystroke("Alt+F4"), Some((0x04, 0x3D)));
        assert_eq!(hid_usage_for_key("Space"), Some(0x2C));
    }
}

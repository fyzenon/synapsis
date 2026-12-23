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

/// Real global trigger for a macro: a keyboard combination (Ctrl, Alt and/or Shift plus one
/// key) polled with GetAsyncKeyState, a mouse button, or none. A bare key is refused so
/// ordinary typing never fires a macro. `key` is one letter A-Z or digit 0-9, stored upper case.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", content = "value")]
pub enum MacroTrigger {
    None,
    Key { ctrl: bool, alt: bool, shift: bool, key: String },
    Mouse { button: MacroButton },
}

impl Default for MacroTrigger {
    fn default() -> Self {
        Self::None
    }
}

impl MacroTrigger {
    pub fn is_bound(&self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn key_valid(&self) -> bool {
        match self {
            Self::Key { ctrl, alt, shift, key } => {
                if !(*ctrl || *alt || *shift) {
                    return false;
                }
                let mut ch = key.chars();
                matches!((ch.next(), ch.next()), (Some(c), None) if c.is_ascii_alphanumeric())
            }
            _ => true,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::None => "No trigger (Play live button only)".into(),
            Self::Key { ctrl, alt, shift, key } => {
                let mut s = String::new();
                if *ctrl { s.push_str("Ctrl+"); }
                if *alt { s.push_str("Alt+"); }
                if *shift { s.push_str("Shift+"); }
                s.push_str(&key.to_ascii_uppercase());
                s
            }
            Self::Mouse { button } => button.label().to_string(),
        }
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

    /// All four modes are real: PlayOnce and RepeatCount play a fixed number of passes;
    /// HoldToRepeat and Toggle loop until the trigger is released / pressed again or Stop is
    /// pressed.
    pub fn all() -> [RepeatMode; 4] {
        [Self::PlayOnce, Self::RepeatCount, Self::HoldToRepeat, Self::Toggle]
    }

    /// Number of passes for one start, or None to loop until cancelled.
    pub fn repeats(self, repeat_count: u32) -> Option<u32> {
        match self {
            Self::PlayOnce => Some(1),
            Self::RepeatCount => Some(repeat_count.max(1)),
            Self::HoldToRepeat | Self::Toggle => None,
        }
    }

    pub fn needs_trigger(self) -> bool {
        matches!(self, Self::HoldToRepeat | Self::Toggle)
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
    /// Legacy free-text note field kept so older profiles load unchanged.
    pub assigned_to: String,
    /// Real key or mouse-button trigger polled globally while Synapsis runs.
    pub trigger: MacroTrigger,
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
            trigger: MacroTrigger::None,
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

    #[test]
    fn repeat_modes_are_all_real_and_map_passes() {
        assert_eq!(RepeatMode::all().len(), 4);
        assert!(RepeatMode::all().contains(&RepeatMode::HoldToRepeat));
        assert!(RepeatMode::all().contains(&RepeatMode::Toggle));
        assert_eq!(RepeatMode::PlayOnce.repeats(9), Some(1));
        assert_eq!(RepeatMode::RepeatCount.repeats(0), Some(1));
        assert_eq!(RepeatMode::RepeatCount.repeats(4), Some(4));
        assert_eq!(RepeatMode::HoldToRepeat.repeats(4), None);
        assert_eq!(RepeatMode::Toggle.repeats(4), None);
        assert!(RepeatMode::HoldToRepeat.needs_trigger());
        assert!(RepeatMode::Toggle.needs_trigger());
        assert!(!RepeatMode::PlayOnce.needs_trigger());
    }

    #[test]
    fn trigger_labels_validation_and_serde_default() {
        let t = MacroTrigger::Key { ctrl: true, alt: false, shift: true, key: "j".into() };
        assert!(t.is_bound());
        assert!(t.key_valid());
        assert_eq!(t.label(), "Ctrl+Shift+J");
        assert_eq!(MacroTrigger::None.label(), "No trigger (Play live button only)");
        assert!(!MacroTrigger::None.is_bound());
        assert_eq!(MacroTrigger::Mouse { button: MacroButton::Back }.label(), "Back button");
        assert!(!MacroTrigger::Key { ctrl: false, alt: false, shift: false, key: String::new() }.key_valid());
        assert!(!MacroTrigger::Key { ctrl: false, alt: false, shift: false, key: "AB".into() }.key_valid());
        assert!(!MacroTrigger::Key { ctrl: false, alt: false, shift: false, key: "!".into() }.key_valid());
        assert!(!MacroTrigger::Key { ctrl: false, alt: false, shift: false, key: "7".into() }.key_valid());
        assert!(MacroTrigger::Key { ctrl: false, alt: true, shift: false, key: "7".into() }.key_valid());
        let mut m = MacroDef::new("b", "B");
        assert_eq!(m.trigger, MacroTrigger::None);
        m.trigger = t.clone();
        let s = serde_json::to_string(&m).unwrap();
        let back: MacroDef = serde_json::from_str(&s).unwrap();
        assert_eq!(back.trigger, t);
        // Older profiles saved without a trigger field load with no trigger.
        let mut v = serde_json::to_value(MacroDef::new("a", "A")).unwrap();
        v.as_object_mut().unwrap().remove("trigger");
        let old: MacroDef = serde_json::from_value(v).unwrap();
        assert_eq!(old.trigger, MacroTrigger::None);
    }
}

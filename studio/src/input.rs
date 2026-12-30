//! Platform-neutral key events. The XAP maps PicoCalc/USB input edges to
//! these; the host tool scripts them. Note entry needs release edges, so
//! both edges arrive (`down`).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Up,
    Down,
    Left,
    Right,
    Enter,
    Esc,
    Tab,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    /// F1..F10.
    F(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: Key,
    pub down: bool,
    pub repeat: bool,
    pub shift: bool,
    pub ctrl: bool,
}

impl KeyEvent {
    pub const fn press(key: Key) -> Self {
        Self { key, down: true, repeat: false, shift: false, ctrl: false }
    }
    pub const fn release(key: Key) -> Self {
        Self { key, down: false, repeat: false, shift: false, ctrl: false }
    }
    pub const fn shift(key: Key) -> Self {
        Self { key, down: true, repeat: false, shift: true, ctrl: false }
    }
    pub const fn ctrl(key: Key) -> Self {
        Self { key, down: true, repeat: false, shift: false, ctrl: true }
    }
}

/// Semitone offset of a piano key (two-row QWERTY layout), from the base
/// octave: lower row Z..M (+ S D G H J), upper row Q..I (+ 2 3 5 6 7).
pub fn piano(c: char) -> Option<u8> {
    Some(match c.to_ascii_lowercase() {
        'z' => 0,
        's' => 1,
        'x' => 2,
        'd' => 3,
        'c' => 4,
        'v' => 5,
        'g' => 6,
        'b' => 7,
        'h' => 8,
        'n' => 9,
        'j' => 10,
        'm' => 11,
        ',' => 12,
        'l' => 13,
        '.' => 14,
        ';' => 15,
        '/' => 16,
        'q' => 12,
        '2' => 13,
        'w' => 14,
        '3' => 15,
        'e' => 16,
        'r' => 17,
        '5' => 18,
        't' => 19,
        '6' => 20,
        'y' => 21,
        '7' => 22,
        'u' => 23,
        'i' => 24,
        '9' => 25,
        'o' => 26,
        '0' => 27,
        'p' => 28,
        _ => return None,
    })
}

pub fn hex_digit(c: char) -> Option<u8> {
    c.to_digit(16).map(|d| d as u8)
}

//! LittleDOʳS input events -> Studio key events, with key repeat.
//!
//! Native PicoCalc codes (firmware convention; codes beyond the ones Border
//! Guard verified are HW-PENDING) and USB HID usages are both accepted.
//! PicoCalc reaches F6..F10 only with Shift, so every screen and action
//! also has a Ctrl or letter binding (see KEYBOARD-REFERENCE.md).
use littletracker_studio::{Key, KeyEvent};

pub const CTRL: u8 = 0x11;
pub const SHIFT: u8 = 0x22;

/// Raw fields of an input KEY event (decoupled from the SDK for tests).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Raw {
    pub code: u16,
    pub modifiers: u8,
    pub down: bool,
    pub usage: bool,
    pub repeat: bool,
}

fn native(code: u16, ctrl: bool) -> Option<Key> {
    Some(match code {
        // Ctrl+letter may arrive as a control character.
        1..=26 if ctrl => Key::Char((b'a' + code as u8 - 1) as char),
        8 | 127 => Key::Backspace,
        9 => Key::Tab,
        10 | 13 => Key::Enter,
        27 | 0xb1 => Key::Esc,
        0xb4 => Key::Left,
        0xb5 => Key::Up,
        0xb6 => Key::Down,
        0xb7 => Key::Right,
        0x81..=0x89 => Key::F((code - 0x80) as u8),
        0x90 => Key::F(10),
        0xd2 => Key::Home,
        0xd4 => Key::Delete,
        0xd5 => Key::End,
        0xd6 => Key::PageUp,
        0xd7 => Key::PageDown,
        32..=126 => Key::Char((code as u8 as char).to_ascii_lowercase()),
        _ => return None,
    })
}

fn usage(code: u16, shift: bool) -> Option<Key> {
    Some(match code {
        4..=29 => Key::Char((b'a' + code as u8 - 4) as char),
        30..=39 => Key::Char(if shift { b"!@#$%^&*()" } else { b"1234567890" }[(code - 30) as usize] as char),
        0x28 => Key::Enter,
        0x29 => Key::Esc,
        0x2a => Key::Backspace,
        0x2b => Key::Tab,
        0x2c => Key::Char(' '),
        0x2d..=0x38 => {
            let t = if shift { b"_+{}||:\"~<>?" } else { b"-=[]\\\\;'`,./" };
            Key::Char(t[(code - 0x2d) as usize] as char)
        }
        0x3a..=0x43 => Key::F((code - 0x39) as u8),
        0x4a => Key::Home,
        0x4b => Key::PageUp,
        0x4c => Key::Delete,
        0x4d => Key::End,
        0x4e => Key::PageDown,
        0x4f => Key::Right,
        0x50 => Key::Left,
        0x51 => Key::Down,
        0x52 => Key::Up,
        _ => return None,
    })
}

pub fn translate(raw: Raw) -> Option<KeyEvent> {
    let ctrl = raw.modifiers & CTRL != 0;
    let shift = raw.modifiers & SHIFT != 0;
    let key = if raw.usage { usage(raw.code, shift)? } else { native(raw.code, ctrl)? };
    // Native shifted symbols arrive already translated ('{' for Shift+[).
    // Shift+letter keeps the letter lowercase with `shift` set; the Studio
    // upper-cases where it types text.
    Some(KeyEvent { key, down: raw.down, repeat: raw.repeat, shift, ctrl })
}

/// Software repeat for navigation keys (the PicoCalc keyboard sends no
/// repeats). Characters do not repeat: they play notes.
pub struct Repeat {
    held: Option<(KeyEvent, u64)>,
}

impl Repeat {
    pub const DELAY_US: u64 = 400_000;
    pub const RATE_US: u64 = 60_000;

    pub const fn new() -> Self {
        Self { held: None }
    }

    pub fn event(&mut self, ev: KeyEvent, now: u64) {
        let repeats = matches!(
            ev.key,
            Key::Up | Key::Down | Key::Left | Key::Right | Key::PageUp | Key::PageDown | Key::Backspace | Key::Delete
        );
        if ev.down && repeats && !ev.repeat {
            self.held = Some((ev, now + Self::DELAY_US));
        } else if !ev.down || ev.repeat {
            if self.held.is_some_and(|(h, _)| h.key == ev.key) || ev.repeat {
                // A source with its own repeats does not need ours.
                self.held = None;
            }
        }
    }

    pub fn clear(&mut self) {
        self.held = None;
    }

    pub fn tick(&mut self, now: u64) -> Option<KeyEvent> {
        let (ev, due) = self.held.as_mut()?;
        if now < *due {
            return None;
        }
        *due = now + Self::RATE_US;
        Some(KeyEvent { repeat: true, ..*ev })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(code: u16, modifiers: u8) -> Option<KeyEvent> {
        translate(Raw { code, modifiers, down: true, usage: false, repeat: false })
    }

    #[test]
    fn native_codes() {
        assert_eq!(n(0xb5, 0).unwrap().key, Key::Up);
        assert_eq!(n(0x81, 0).unwrap().key, Key::F(1));
        assert_eq!(n(0x90, SHIFT).unwrap().key, Key::F(10));
        assert_eq!(n(b'Q' as u16, SHIFT).unwrap(), KeyEvent { shift: true, ..KeyEvent::press(Key::Char('q')) });
        // Ctrl+Z as a control character, Ctrl+I not taken for Tab.
        assert_eq!(n(26, CTRL).unwrap(), KeyEvent::ctrl(Key::Char('z')));
        assert_eq!(n(9, CTRL).unwrap(), KeyEvent::ctrl(Key::Char('i')));
        assert_eq!(n(9, 0).unwrap().key, Key::Tab);
        assert_eq!(n(b'{' as u16, SHIFT).unwrap().key, Key::Char('{'));
        assert!(n(0x200, 0).is_none());
    }

    #[test]
    fn usages() {
        let u = |code, modifiers| translate(Raw { code, modifiers, down: true, usage: true, repeat: false }).unwrap().key;
        assert_eq!(u(0x14, 0), Key::Char('q'));
        assert_eq!(u(0x2f, SHIFT), Key::Char('{'));
        assert_eq!(u(0x3a, 0), Key::F(1));
        assert_eq!(u(0x52, 0), Key::Up);
    }

    #[test]
    fn repeat_navigation_only() {
        let mut r = Repeat::new();
        r.event(KeyEvent::press(Key::Down), 0);
        assert!(r.tick(100_000).is_none());
        assert_eq!(r.tick(400_000).unwrap().key, Key::Down);
        assert!(r.tick(420_000).is_none());
        assert!(r.tick(460_000).is_some());
        r.event(KeyEvent::release(Key::Down), 470_000);
        assert!(r.tick(900_000).is_none());
        r.event(KeyEvent::press(Key::Char('q')), 0);
        assert!(r.tick(900_000).is_none());
    }
}

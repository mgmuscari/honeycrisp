//! `KeyboardEvent` → the byte the IIgs keyboard sends: the same bytes the
//! desktop's `ascii_for`, `shifted_symbol` and `keypad_char` give.

/// The keypad by `code` (it flags KEYPAD, so games can tell it from the top
/// row), whatever Num Lock makes of `key`.
fn keypad(code: &str) -> Option<u8> {
    let d = code.strip_prefix("Numpad")?;
    Some(match d {
        "Decimal" => b'.', "Divide" => b'/', "Multiply" => b'*', "Subtract" => b'-',
        "Add" => b'+', "Enter" => 0x0D,
        _ if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() => d.as_bytes()[0],
        _ => return None,
    })
}

/// The key cap from `code`, plain and shifted (as the desktop's
/// `shifted_symbol`): for when `key` isn't the cap (Option combinations and
/// dead keys on a Mac).
fn key_cap(code: &str, shift: bool, caps: bool) -> Option<u8> {
    if let Some(c) = code.strip_prefix("Key").filter(|c| c.len() == 1) {
        let c = c.as_bytes()[0];
        return Some(if shift || caps { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() });
    }
    let (plain, sh) = match code {
        "Digit0" => (b'0', b')'), "Digit1" => (b'1', b'!'), "Digit2" => (b'2', b'@'),
        "Digit3" => (b'3', b'#'), "Digit4" => (b'4', b'$'), "Digit5" => (b'5', b'%'),
        "Digit6" => (b'6', b'^'), "Digit7" => (b'7', b'&'), "Digit8" => (b'8', b'*'),
        "Digit9" => (b'9', b'('), "Space" => (b' ', b' '), "Minus" => (b'-', b'_'),
        "Equal" => (b'=', b'+'), "BracketLeft" => (b'[', b'{'), "BracketRight" => (b']', b'}'),
        "Backslash" => (b'\\', b'|'), "Semicolon" => (b';', b':'), "Quote" => (b'\'', b'"'),
        "Comma" => (b',', b'<'), "Period" => (b'.', b'>'), "Slash" => (b'/', b'?'),
        "Backquote" => (b'`', b'~'),
        _ => return None,
    };
    Some(if shift { sh } else { plain })
}

/// `key` is `KeyboardEvent.key` (already shifted: "A", "!"), `code` its
/// physical key ("Numpad8" vs "Digit8"), `mods` the `adb::modkey` bits held.
/// With Option, `key` is whatever the host composed, so the cap comes from
/// `code`. Returns the byte and whether it came from the keypad.
pub fn key_event(key: &str, code: &str, mods: u8) -> Option<(u8, bool)> {
    use honeycrisp::adb::modkey::{CAPS, CONTROL, OPTION, SHIFT};
    if let Some(c) = keypad(code) { return Some((c, true)); }
    let cap = || key_cap(code, mods & SHIFT != 0, mods & CAPS != 0);
    let c = match key {
        "Enter" => 0x0D,
        "Escape" => 0x1B,
        "Backspace" | "Delete" => 0x7F,
        "Tab" => 0x09,
        "ArrowLeft" => 0x08,
        "ArrowRight" => 0x15,
        "ArrowUp" => 0x0B,
        "ArrowDown" => 0x0A,
        _ if mods & OPTION != 0 => cap()?,
        _ if key.len() == 1 && key.as_bytes()[0].is_ascii_graphic() || key == " " => key.as_bytes()[0],
        _ => cap()?,
    };
    Some((if mods & CONTROL != 0 && c.is_ascii_alphabetic() { c.to_ascii_uppercase() & 0x1F } else { c }, false))
}

#[cfg(test)]
mod tests {
    use super::key_event;
    use honeycrisp::adb::modkey::{CAPS, CONTROL, OPTION, SHIFT};

    #[test]
    fn named_keys() {
        assert_eq!(key_event("Enter", "Enter", 0), Some((0x0D, false)));
        assert_eq!(key_event("Escape", "Escape", 0), Some((0x1B, false)));
        assert_eq!(key_event("Backspace", "Backspace", 0), Some((0x7F, false)));
        assert_eq!(key_event("Delete", "Delete", 0), Some((0x7F, false)));
        assert_eq!(key_event("Tab", "Tab", 0), Some((0x09, false)));
        assert_eq!(key_event("ArrowLeft", "ArrowLeft", 0), Some((0x08, false)));
        assert_eq!(key_event("ArrowRight", "ArrowRight", 0), Some((0x15, false)));
        assert_eq!(key_event("ArrowUp", "ArrowUp", 0), Some((0x0B, false)));
        assert_eq!(key_event("ArrowDown", "ArrowDown", 0), Some((0x0A, false)));
        assert_eq!(key_event("Shift", "ShiftLeft", 0), None);
        assert_eq!(key_event("Meta", "MetaLeft", 0), None);
        assert_eq!(key_event("F5", "F5", 0), None);
    }

    #[test]
    fn letters_shift_and_control() {
        assert_eq!(key_event("a", "KeyA", 0), Some((b'a', false)));
        assert_eq!(key_event("A", "KeyA", 0), Some((b'A', false)), "shift or caps lock");
        assert_eq!(key_event("c", "KeyC", CONTROL), Some((0x03, false)), "Control-C");
        assert_eq!(key_event("Z", "KeyZ", CONTROL), Some((0x1A, false)));
    }

    #[test]
    fn symbols_come_already_shifted() {
        assert_eq!(key_event("1", "Digit1", 0), Some((b'1', false)));
        assert_eq!(key_event("!", "Digit1", 0), Some((b'!', false)));
        assert_eq!(key_event(")", "Digit0", 0), Some((b')', false)));
        assert_eq!(key_event(" ", "Space", 0), Some((b' ', false)));
        assert_eq!(key_event("_", "Minus", 0), Some((b'_', false)));
        assert_eq!(key_event("{", "BracketLeft", 0), Some((b'{', false)));
        assert_eq!(key_event("|", "Backslash", 0), Some((b'|', false)));
        assert_eq!(key_event("\"", "Quote", 0), Some((b'"', false)));
        assert_eq!(key_event("?", "Slash", 0), Some((b'?', false)));
        assert_eq!(key_event("~", "Backquote", 0), Some((b'~', false)));
        assert_eq!(key_event("[", "BracketLeft", CONTROL), Some((b'[', false)), "Control only changes letters");
    }

    #[test]
    fn the_numeric_keypad_types_its_characters() {
        assert_eq!(key_event("8", "Numpad8", 0), Some((b'8', true)));
        assert_eq!(key_event("0", "Numpad0", 0), Some((b'0', true)));
        assert_eq!(key_event(".", "NumpadDecimal", 0), Some((b'.', true)));
        assert_eq!(key_event("+", "NumpadAdd", 0), Some((b'+', true)));
        assert_eq!(key_event("Enter", "NumpadEnter", 0), Some((0x0D, true)));
        assert_eq!(key_event("ArrowUp", "Numpad8", 0), Some((b'8', true)), "Num Lock off: still the keypad");
        assert_eq!(key_event("8", "Digit8", 0), Some((b'8', false)), "the top row isn't the keypad");
    }

    #[test]
    fn option_letters_fall_back_to_the_key_cap() {
        // macOS: Option-A types "å" and Option-E is a dead key; the IIgs wants
        // the key itself, with Option in the modifiers.
        assert_eq!(key_event("å", "KeyA", 0), Some((b'a', false)));
        assert_eq!(key_event("Dead", "KeyE", 0), Some((b'e', false)));
        assert_eq!(key_event("¡", "Digit1", 0), Some((b'1', false)));
        assert_eq!(key_event("“", "BracketLeft", 0), Some((b'[', false)));
    }

    #[test]
    fn shift_option_keeps_shift() {
        // Shift-Option on a Mac: "Å", "⁄", "¿". The IIgs wants A, !, ?.
        assert_eq!(key_event("Å", "KeyA", SHIFT | OPTION), Some((b'A', false)));
        assert_eq!(key_event("⁄", "Digit1", SHIFT | OPTION), Some((b'!', false)));
        assert_eq!(key_event("¿", "Slash", SHIFT | OPTION), Some((b'?', false)));
        assert_eq!(key_event("å", "KeyA", CAPS | OPTION), Some((b'A', false)), "caps lock shifts letters");
        assert_eq!(key_event("÷", "Slash", CAPS | OPTION), Some((b'/', false)), "but not symbols");
        // Option with a key whose composed character is ASCII: still the cap.
        assert_eq!(key_event("a", "KeyA", OPTION), Some((b'a', false)));
    }
}

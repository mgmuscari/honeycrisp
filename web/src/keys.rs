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

/// The unshifted key cap, from `code`: for when `key` isn't ASCII (Option
/// combinations and dead keys on a Mac).
fn key_cap(code: &str) -> Option<u8> {
    if let Some(c) = code.strip_prefix("Key").or_else(|| code.strip_prefix("Digit")) {
        return (c.len() == 1).then(|| c.as_bytes()[0].to_ascii_lowercase());
    }
    Some(match code {
        "Space" => b' ', "Minus" => b'-', "Equal" => b'=', "BracketLeft" => b'[',
        "BracketRight" => b']', "Backslash" => b'\\', "Semicolon" => b';', "Quote" => b'\'',
        "Comma" => b',', "Period" => b'.', "Slash" => b'/', "Backquote" => b'`',
        _ => return None,
    })
}

/// `key` is `KeyboardEvent.key` (already shifted: "A", "!"), `code` its
/// physical key ("Numpad8" vs "Digit8"). Returns the byte and whether it
/// came from the keypad.
pub fn key_event(key: &str, code: &str, ctrl: bool) -> Option<(u8, bool)> {
    if let Some(c) = keypad(code) { return Some((c, true)); }
    let c = match key {
        "Enter" => 0x0D,
        "Escape" => 0x1B,
        "Backspace" | "Delete" => 0x7F,
        "Tab" => 0x09,
        "ArrowLeft" => 0x08,
        "ArrowRight" => 0x15,
        "ArrowUp" => 0x0B,
        "ArrowDown" => 0x0A,
        _ if key.len() == 1 && key.as_bytes()[0].is_ascii_graphic() || key == " " => key.as_bytes()[0],
        _ => key_cap(code)?,
    };
    Some((if ctrl && c.is_ascii_alphabetic() { c.to_ascii_uppercase() & 0x1F } else { c }, false))
}

#[cfg(test)]
mod tests {
    use super::key_event;

    #[test]
    fn named_keys() {
        assert_eq!(key_event("Enter", "Enter", false), Some((0x0D, false)));
        assert_eq!(key_event("Escape", "Escape", false), Some((0x1B, false)));
        assert_eq!(key_event("Backspace", "Backspace", false), Some((0x7F, false)));
        assert_eq!(key_event("Delete", "Delete", false), Some((0x7F, false)));
        assert_eq!(key_event("Tab", "Tab", false), Some((0x09, false)));
        assert_eq!(key_event("ArrowLeft", "ArrowLeft", false), Some((0x08, false)));
        assert_eq!(key_event("ArrowRight", "ArrowRight", false), Some((0x15, false)));
        assert_eq!(key_event("ArrowUp", "ArrowUp", false), Some((0x0B, false)));
        assert_eq!(key_event("ArrowDown", "ArrowDown", false), Some((0x0A, false)));
        assert_eq!(key_event("Shift", "ShiftLeft", false), None);
        assert_eq!(key_event("Meta", "MetaLeft", false), None);
        assert_eq!(key_event("F5", "F5", false), None);
    }

    #[test]
    fn letters_shift_and_control() {
        assert_eq!(key_event("a", "KeyA", false), Some((b'a', false)));
        assert_eq!(key_event("A", "KeyA", false), Some((b'A', false)), "shift or caps lock");
        assert_eq!(key_event("c", "KeyC", true), Some((0x03, false)), "Control-C");
        assert_eq!(key_event("Z", "KeyZ", true), Some((0x1A, false)));
    }

    #[test]
    fn symbols_come_already_shifted() {
        assert_eq!(key_event("1", "Digit1", false), Some((b'1', false)));
        assert_eq!(key_event("!", "Digit1", false), Some((b'!', false)));
        assert_eq!(key_event(")", "Digit0", false), Some((b')', false)));
        assert_eq!(key_event(" ", "Space", false), Some((b' ', false)));
        assert_eq!(key_event("_", "Minus", false), Some((b'_', false)));
        assert_eq!(key_event("{", "BracketLeft", false), Some((b'{', false)));
        assert_eq!(key_event("|", "Backslash", false), Some((b'|', false)));
        assert_eq!(key_event("\"", "Quote", false), Some((b'"', false)));
        assert_eq!(key_event("?", "Slash", false), Some((b'?', false)));
        assert_eq!(key_event("~", "Backquote", false), Some((b'~', false)));
        assert_eq!(key_event("[", "BracketLeft", true), Some((b'[', false)), "Control only changes letters");
    }

    #[test]
    fn the_numeric_keypad_types_its_characters() {
        assert_eq!(key_event("8", "Numpad8", false), Some((b'8', true)));
        assert_eq!(key_event("0", "Numpad0", false), Some((b'0', true)));
        assert_eq!(key_event(".", "NumpadDecimal", false), Some((b'.', true)));
        assert_eq!(key_event("+", "NumpadAdd", false), Some((b'+', true)));
        assert_eq!(key_event("Enter", "NumpadEnter", false), Some((0x0D, true)));
        assert_eq!(key_event("ArrowUp", "Numpad8", false), Some((b'8', true)), "Num Lock off: still the keypad");
        assert_eq!(key_event("8", "Digit8", false), Some((b'8', false)), "the top row isn't the keypad");
    }

    #[test]
    fn option_letters_fall_back_to_the_key_cap() {
        // macOS: Option-A types "å" and Option-E is a dead key; the IIgs wants
        // the key itself, with Option in the modifiers.
        assert_eq!(key_event("å", "KeyA", false), Some((b'a', false)));
        assert_eq!(key_event("Dead", "KeyE", false), Some((b'e', false)));
        assert_eq!(key_event("¡", "Digit1", false), Some((b'1', false)));
        assert_eq!(key_event("“", "BracketLeft", false), Some((b'[', false)));
    }
}

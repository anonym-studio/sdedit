//! GPUI のキー入力を libghostty のキーに変換する。
//! 文字の入力は入力ハンドラー（IME）が扱うため、ここでは扱わない。

use gpui::Keystroke;
use libghostty_vt::key::{Action, Encoder, Event, Key, Mods};
use libghostty_vt::Terminal;

/// 端末へ送るバイト列。入力ハンドラーに任せるキーは `None`。
pub fn encode(terminal: &Terminal<'_>, stroke: &Keystroke) -> Option<Vec<u8>> {
    let modifiers = stroke.modifiers;
    if modifiers.platform {
        return None;
    }
    let (key, text) = match stroke.key.as_str() {
        "enter" => (Key::Enter, Some("\r")),
        "tab" => (Key::Tab, Some("\t")),
        "backspace" => (Key::Backspace, None),
        "escape" => (Key::Escape, None),
        "delete" => (Key::Delete, None),
        "home" => (Key::Home, None),
        "end" => (Key::End, None),
        "pageup" => (Key::PageUp, None),
        "pagedown" => (Key::PageDown, None),
        "up" => (Key::ArrowUp, None),
        "down" => (Key::ArrowDown, None),
        "left" => (Key::ArrowLeft, None),
        "right" => (Key::ArrowRight, None),
        "space" if modifiers.control => (Key::Space, Some(" ")),
        other if modifiers.control || modifiers.alt => (letter(other)?, Some(other)),
        _ => return None,
    };

    let mut mods = Mods::empty();
    mods.set(Mods::SHIFT, modifiers.shift);
    mods.set(Mods::CTRL, modifiers.control);
    mods.set(Mods::ALT, modifiers.alt);

    let mut event = Event::new().ok()?;
    event.set_action(Action::Press).set_key(key).set_mods(mods);
    if let Some(text) = text {
        event.set_utf8(Some(text));
        if let Some(first) = text.chars().next() {
            event.set_unshifted_codepoint(first);
        }
    }
    let mut encoder = Encoder::new().ok()?;
    encoder.set_options_from_terminal(terminal);
    let mut bytes = Vec::new();
    encoder.encode_to_vec(&event, &mut bytes).ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

fn letter(name: &str) -> Option<Key> {
    const LETTERS: [Key; 26] = [
        Key::A,
        Key::B,
        Key::C,
        Key::D,
        Key::E,
        Key::F,
        Key::G,
        Key::H,
        Key::I,
        Key::J,
        Key::K,
        Key::L,
        Key::M,
        Key::N,
        Key::O,
        Key::P,
        Key::Q,
        Key::R,
        Key::S,
        Key::T,
        Key::U,
        Key::V,
        Key::W,
        Key::X,
        Key::Y,
        Key::Z,
    ];
    let mut chars = name.chars();
    let letter = chars.next().filter(char::is_ascii_lowercase)?;
    if chars.next().is_some() {
        return None;
    }
    Some(LETTERS[usize::from(letter as u8 - b'a')])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_control_keys_and_leaves_text_to_the_input_method() {
        let mut terminal = Terminal::new(10, 2).unwrap();
        fn key(terminal: &Terminal<'_>, name: &'static str) -> Option<Vec<u8>> {
            encode(terminal, &Keystroke::parse(name).unwrap())
        }
        assert_eq!(key(&terminal, "enter"), Some(b"\r".to_vec()));
        assert_eq!(key(&terminal, "ctrl-c"), Some(vec![3]));
        assert_eq!(key(&terminal, "up"), Some(b"\x1b[A".to_vec()));
        // アプリケーションのカーソルキーモード（vim など）。
        terminal.vt_write(b"\x1b[?1h");
        assert_eq!(key(&terminal, "up"), Some(b"\x1bOA".to_vec()));
        assert_eq!(key(&terminal, "a"), None);
        assert_eq!(key(&terminal, "cmd-c"), None);
    }
}

//! A value the owner gave Ares Connect to type: never printed, serialized or cloned.

use zeroize::Zeroizing;

const TYPED_LIMIT: usize = 64;
const SPACE: u8 = 0x2c;
const PERIOD: u8 = 0x37;
const COMMA: u8 = 0x36;

pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(value: String) -> Secret {
        Secret(Zeroizing::new(value))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    /// (shift, keyboard usage) of each character, when all can be typed: the
    /// pasteboard makes iOS ask permission, and the paste is lost.
    // ponytail: only characters that sit on the same key on the QWERTY layouts of
    // es, en and pt. Symbols and AZERTY/QWERTZ need the iPhone's layout.
    pub fn keys(&self) -> Option<Zeroizing<Vec<(bool, u8)>>> {
        if !(1..=TYPED_LIMIT).contains(&self.0.len()) {
            return None;
        }
        let mut keys = Zeroizing::new(Vec::with_capacity(self.0.len()));
        for byte in self.0.bytes() {
            keys.push(match byte {
                b'a'..=b'z' => (false, 0x04 + (byte - b'a')),
                b'A'..=b'Z' => (true, 0x04 + (byte - b'A')),
                b' ' => (false, SPACE),
                b'.' => (false, PERIOD),
                b',' => (false, COMMA),
                _ => (false, digit_usage(byte)?),
            });
        }
        Some(keys)
    }
}

/// USB HID keyboard usage of an ASCII digit.
pub fn digit_usage(digit: u8) -> Option<u8> {
    match digit {
        b'0' => Some(0x27),
        b'1'..=b'9' => Some(0x1e + (digit - b'1')),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(value: &str) -> Option<Vec<(bool, u8)>> {
        Secret::new(value.into()).keys().map(|keys| keys.to_vec())
    }

    #[test]
    fn a_short_value_of_stable_characters_is_typed_key_by_key() {
        assert_eq!(
            keys("0129"),
            Some(vec![
                (false, 0x27),
                (false, 0x1e),
                (false, 0x1f),
                (false, 0x26)
            ])
        );
        assert_eq!(
            keys("aZ .,"),
            Some(vec![
                (false, 0x04),
                (true, 0x1d),
                (false, 0x2c),
                (false, 0x37),
                (false, 0x36)
            ])
        );
        assert!(keys(&"1".repeat(64)).is_some());
        assert_eq!(keys(&"1".repeat(65)), None);
        assert_eq!(keys(""), None);
    }

    #[test]
    fn a_character_that_moves_between_layouts_is_not_typed() {
        for value in ["a@b", "a-b", "a_b", "ñ", "１２", "a\n"] {
            assert_eq!(keys(value), None, "{value:?}");
        }
    }
}

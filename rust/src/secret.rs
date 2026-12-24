//! A value the owner gave Ares Connect to type: never printed, serialized or cloned.

use zeroize::Zeroizing;

const DIGITS_LIMIT: usize = 64;

pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(value: String) -> Secret {
        Secret(Zeroizing::new(value))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Keyboard usages when it is 1 to 64 ASCII digits.
    pub fn digits(&self) -> Option<Vec<u8>> {
        if !(1..=DIGITS_LIMIT).contains(&self.0.len()) {
            return None;
        }
        self.0.bytes().map(digit_usage).collect()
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

    #[test]
    fn only_a_short_ascii_number_is_typed_as_digits() {
        let digits = |value: &str| Secret::new(value.into()).digits();
        assert_eq!(digits("0129"), Some(vec![0x27, 0x1e, 0x1f, 0x26]));
        assert_eq!(digits(""), None);
        assert_eq!(digits("12a"), None);
        assert_eq!(digits("１２"), None);
        assert!(digits(&"1".repeat(64)).is_some());
        assert_eq!(digits(&"1".repeat(65)), None);
    }
}

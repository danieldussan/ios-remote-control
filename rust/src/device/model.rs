//! What a `ProductType` says about an iPhone or iPad.

/// How a locked screen gets to the passcode keypad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// Home, then a swipe up.
    Swipe,
    /// Home, then "Use passcode" on the Touch ID sheet.
    TapPasscode,
}

/// The iPads with a home button and Touch ID that run a current iPadOS, from Apple's
/// "Identify your iPad model". Others have Face ID or Touch ID in the top button.
const HOME_BUTTON_IPADS: [&str; 16] = [
    // 6th, 7th, 8th and 9th generation.
    "iPad7,5", "iPad7,6", "iPad7,11", "iPad7,12", "iPad11,6", "iPad11,7", "iPad12,1", "iPad12,2",
    // mini 5 and Air 3.
    "iPad11,1", "iPad11,2", "iPad11,3", "iPad11,4",
    // Pro 12.9" (2nd) and Pro 10.5".
    "iPad7,1", "iPad7,2", "iPad7,3", "iPad7,4",
];

/// `None`: automatic unlock is not offered. Nothing is tapped blind on an unlisted model.
pub fn way(model: &str) -> Option<Way> {
    if model.starts_with("iPhone") {
        return Some(Way::Swipe);
    }
    HOME_BUTTON_IPADS
        .contains(&model)
        .then_some(Way::TapPasscode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_ipads_are_tapped() {
        assert_eq!(way("iPhone17,1"), Some(Way::Swipe));
        assert_eq!(way("iPad12,1"), Some(Way::TapPasscode));
        // Face ID (Pro 11), Touch ID in the top button (Air 4, mini 6, iPad 10th), unknown.
        for other in [
            "iPad8,1",
            "iPad13,1",
            "iPad14,1",
            "iPad13,18",
            "iPad99,1",
            "",
            "Watch7,1",
        ] {
            assert_eq!(way(other), None, "{other}");
        }
    }
}

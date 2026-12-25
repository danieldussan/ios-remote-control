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

/// 8, 8 Plus and SE (2020, 2022); every model before the 10 has one too.
const HOME_BUTTON_IPHONES: [&str; 6] = [
    "iPhone10,1",
    "iPhone10,2",
    "iPhone10,4",
    "iPhone10,5",
    "iPhone12,8",
    "iPhone14,6",
];

/// A swipe from the bottom edge opens Control Center on these.
fn has_home_button(iphone: &str) -> bool {
    let generation = iphone
        .strip_prefix("iPhone")
        .and_then(|rest| rest.split(',').next()?.parse::<u32>().ok());
    !generation.is_some_and(|n| n >= 10) || HOME_BUTTON_IPHONES.contains(&iphone)
}

/// `None`: automatic unlock is not offered. Nothing is tapped blind on an unlisted model.
pub fn way(model: &str) -> Option<Way> {
    if model.starts_with("iPhone") {
        return (!has_home_button(model)).then_some(Way::Swipe);
    }
    HOME_BUTTON_IPADS
        .contains(&model)
        .then_some(Way::TapPasscode)
}

/// "iPad" or "iPhone"; the latter while the model is unknown.
pub fn kind(model: Option<&str>) -> &'static str {
    match model {
        Some(model) if model.starts_with("iPad") => "iPad",
        _ => "iPhone",
    }
}

/// A message about one device, naming it for what it is. The texts say "iPhone".
pub fn wording(text: &str, model: Option<&str>) -> String {
    text.replace("iPhone", kind(model))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ipad_is_called_an_ipad() {
        let ipad = wording("el iPhone está bloqueado", Some("iPad12,1"));
        assert_eq!(ipad, "el iPad está bloqueado");
        for other in [Some("iPhone17,1"), None] {
            assert_eq!(wording("el iPhone", other), "el iPhone");
        }
    }

    #[test]
    fn an_iphone_with_a_home_button_is_not_offered_unlock() {
        // 6s, 7, 8, 8 Plus, SE of 2020 and of 2022.
        for home in [
            "iPhone8,1",
            "iPhone9,3",
            "iPhone10,1",
            "iPhone10,5",
            "iPhone12,8",
            "iPhone14,6",
            "iPhone",
        ] {
            assert_eq!(way(home), None, "{home}");
        }
        // X, XR, 11, 12, 13 mini, 16e.
        for other in [
            "iPhone10,3",
            "iPhone10,6",
            "iPhone11,8",
            "iPhone12,1",
            "iPhone13,2",
            "iPhone14,4",
            "iPhone17,5",
        ] {
            assert_eq!(way(other), Some(Way::Swipe), "{other}");
        }
    }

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

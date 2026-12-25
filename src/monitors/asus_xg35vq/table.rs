//! The settings of the ASUS ROG Strix XG35VQ. Each code is listed by the
//! monitor in `evidence/capabilities.txt`. A standard code has the values
//! the standard (MCCS 2.2) gives it; a code of the maker (`DC`, `E2` to
//! `EB`) has the name and the values of ASUS' own program, DisplayWidget:
//! `evidence/displaywidget.txt`. What neither names is left out:
//! `docs/asus-xg35vq.md`.

use crate::settings::{levels, vcp, warn, Kind, Setting, OFF_ON};

/// The codes that ASUS' program names: `evidence/displaywidget.txt`.
#[cfg(test)]
const NAMED_BY_THE_MAKER: &[u8] = &[0x8A, 0xDC, 0xE2, 0xE4, 0xE6, 0xE9, 0xEA, 0xEB];

pub static SETTINGS: &[Setting] = &[
    // ---- Input
    warn(
        vcp("input", "input", 0x60, "", Kind::Choice(&[(0x0F, "displayport"), (0x11, "hdmi-1"), (0x12, "hdmi-2")])),
        "the monitor leaves this computer, and can be brought back only from the other input or its own buttons",
    ),
    // ---- Picture
    vcp("brightness", "picture", 0x10, "", levels(100)),
    vcp("contrast", "picture", 0x12, "", levels(100)),
    vcp("picture-mode", "picture", 0xDC, "viewmodes", Kind::Choice(&[
        (0x11, "racing"),
        (0x12, "rts-rpg"),
        (0x13, "fps"),
        (0x14, "moba"),
        (0x0D, "srgb"),
        (0x0B, "scenery"),
        (0x03, "cinema"),
        (0x0E, "user"),
    ])),
    vcp("smart-contrast", "picture", 0xE4, "pref_enable_ascr", Kind::Choice(OFF_ON)),
    // ---- Color
    vcp("color-preset", "color", 0x14, "", Kind::Choice(&[(0x05, "6500k"), (0x06, "7500k"), (0x08, "9300k"), (0x0B, "user")])),
    vcp("red-gain", "color", 0x16, "", levels(100)),
    vcp("green-gain", "color", 0x18, "", levels(100)),
    vcp("blue-gain", "color", 0x1A, "", levels(100)),
    vcp("saturation", "color", 0x8A, "slider_saturation", levels(100)),
    vcp("blue-light-filter", "color", 0xE6, "blue_light_filter", levels(4)),
    // ---- Game
    vcp("trace-free", "game", 0xE2, "slider_trace_free", levels(5)),
    // ---- Sound
    vcp("volume", "sound", 0x62, "", levels(100)),
    vcp("mute", "sound", 0x8D, "", Kind::Choice(&[(2, "off"), (1, "on")])),
    // ---- Menu and light
    vcp("power-indicator", "light", 0xEA, "pref_power_indicator", Kind::Choice(OFF_ON)),
    warn(
        vcp("key-lock", "menu", 0xE9, "pref_key_lock", Kind::Choice(OFF_ON)),
        "with the keys locked, the buttons of the monitor do nothing: if no computer can reach the monitor then, nothing can",
    ),
    warn(
        vcp("power-key-lock", "menu", 0xEB, "pref_power_key_lock", Kind::Choice(OFF_ON)),
        "with the power key locked, the monitor cannot be turned off or on at its own button",
    ),
    // ---- Power
    warn(
        vcp("power", "power", 0xD6, "", Kind::Choice(&[(1, "on"), (5, "hard-off")])),
        "hard-off takes the picture away, and the monitor does not hear this computer again until its power button is pressed",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Code;

    /// The codes that the monitor lists in `evidence/capabilities.txt`, each
    /// with the values it lists for it (none where it names the code alone).
    fn listed() -> Vec<(u8, Vec<u16>)> {
        let all = include_str!("evidence/capabilities.txt");
        let from = all.find("vcp(").unwrap() + 4;
        let (mut codes, mut depth, mut token) = (Vec::<(u8, Vec<u16>)>::new(), 0, String::new());
        for symbol in all[from..].chars() {
            if matches!(symbol, '(' | ')' | ' ') {
                if !token.is_empty() {
                    let number = u16::from_str_radix(&token, 16).unwrap();
                    match depth {
                        0 => codes.push((number as u8, Vec::new())),
                        _ => codes.last_mut().unwrap().1.push(number),
                    }
                    token.clear();
                }
                match symbol {
                    '(' => depth += 1,
                    ')' if depth == 0 => break,
                    ')' => depth -= 1,
                    _ => {}
                }
            } else {
                token.push(symbol);
            }
        }
        codes
    }

    #[test]
    fn the_monitor_lists_each_code_and_each_value_of_the_table() {
        let listed = listed();
        assert!(listed.iter().any(|(code, values)| *code == 0x60 && values == &[0x11, 0x12, 0x13, 0x0F]), "the list was not read right");
        for (index, setting) in SETTINGS.iter().enumerate() {
            assert!(SETTINGS[index + 1..].iter().all(|other| other.name != setting.name && other.code != setting.code));
            let Code::Vcp(code) = setting.code else { panic!("{} is not a standard code", setting.name) };
            // A code of the maker, or one whose values the standard does not
            // give, is here only with the name of the maker's program.
            assert_eq!(setting.philips.is_empty(), !NAMED_BY_THE_MAKER.contains(&code), "{}", setting.name);
            assert!(code < 0xDC || NAMED_BY_THE_MAKER.contains(&code), "{} is a maker's code that nobody named", setting.name);
            let values = &listed.iter().find(|(known, _)| *known == code).unwrap_or_else(|| panic!("{} is not listed", setting.name)).1;
            match setting.kind {
                Kind::Choice(choices) => assert!(choices.iter().all(|(value, _)| values.contains(value)), "{} has a value that is not listed", setting.name),
                // A range of the maker's code: every step is listed.
                Kind::Range { min, max: Some(max) } if !values.is_empty() => assert!((min..=max).all(|value| values.contains(&value)), "{}", setting.name),
                _ => {}
            }
        }
    }
}

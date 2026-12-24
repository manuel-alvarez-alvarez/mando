//! Every setting of the 49M2C8900 that this program can read or change.
//!
//! A setting is in this table only if both hold:
//! - the monitor lists its code in its capability string
//!   (`evidence/capabilities.txt`), and for a choice, each value;
//! - the Philips program (Evnia Precision Center 1.15.0) names the code, and
//!   for a choice, the values (`evidence/philips-names.txt`).
//!
//! Nothing else is ever sent: the same channel carries the maker's service
//! commands. What the table leaves out, and why, is in `docs/philips-49m2c8900.md`.
//! A setting of more than one command is written by `layout.rs`.

use crate::settings::{levels, part, tpv, vcp, warn, Code, Kind, Part, Setting, FREE, OFF_ON};

const PICTURE_BLINKS: &str = "the picture goes away for a moment";

pub const KVM: &str = "kvm";
pub const INPUT: &str = "input";
pub const PIP_MODE: &str = "pip-mode";
pub const PIP_SOURCE: &str = "pip-source";
pub const PIP_SIZE: &str = "pip-size";
pub const PIP_PLACE: &str = "pip-place";
pub const PIP_SWAP: &str = "pip-swap";
pub const AUDIO_SOURCE: &str = "audio-source";

pub static SETTINGS: &[Setting] = &[
    // ---- Input and USB
    warn(
        part(
            vcp(INPUT, "input", 0x60, "OP_60_InputSource", Kind::Choice(&[
                (0x0F, "displayport"),
                (0x11, "hdmi-1"),
                (0x12, "hdmi-2"),
                (0x15, "usb-c"),
            ])),
            Part::Low,
        ),
        "the monitor leaves this computer; it went on hearing it in a test of 15 seconds, not longer",
    ),
    vcp("input-auto", "input", 0xED, "OP_ED_InputAuto", Kind::Choice(OFF_ON)),
    tpv(KVM, "input", 0x15, "EXT_OP_E2A0_15_KVM", Kind::Choice(&[(0, "auto"), (1, "usb-c"), (2, "usb-up")])),
    tpv("usb-standby", "input", 0x13, "EXT_OP_E2A0_13_USB_StandbyMode", Kind::Choice(OFF_ON)),
    warn(
        tpv("usb-c-speed", "input", 0x12, "EXT_OP_E2A0_12_USB_C_Setting", Kind::Choice(&[
            (0, "usb-2.0"),
            (1, "usb-3.2"),
        ])),
        "the USB-C link starts again: the picture and the hub of a USB-C computer drop for a moment",
    ),
    warn(
        tpv("hdmi-1-rate", "input", 0x3A, "EXT_OP_E2A0_3A_HDMI1RefreshRate", Kind::Choice(&[
            (0, "120hz"),
            (5, "240hz"),
        ])),
        "the HDMI computer sees a new display",
    ),
    warn(
        tpv("hdmi-2-rate", "input", 0x3B, "EXT_OP_E2A0_3B_HDMI2RefreshRate", Kind::Choice(&[
            (0, "120hz"),
            (5, "240hz"),
        ])),
        "the HDMI computer sees a new display",
    ),
    tpv("cec", "input", 0x17, "EXT_OP_E2A0_17_CEC", Kind::Choice(OFF_ON)),
    // ---- A second picture: in a corner (PIP) or side by side (PBP).
    // `src/layout.rs` writes these four together, as the Philips program does.
    warn(
        vcp(PIP_MODE, "pip", 0xA5, "OP_A5_WindowSelect", Kind::Choice(&[(0x000, "off"), (0x100, "pip"), (0x200, "pbp")])),
        "the screen is divided anew: the picture of this computer changes its size or loses a corner",
    ),
    part(
        vcp(PIP_SOURCE, "pip", 0x60, "OP_60_InputSource", Kind::Choice(&[
            (0x21, "hdmi-1"),
            (0x22, "hdmi-2"),
            (0x2F, "displayport"),
            (0x35, "usb-c"),
        ])),
        Part::High,
    ),
    part(
        vcp(PIP_SIZE, "pip", 0xEC, "OP_EC_PIPPBPSizeLocation", Kind::Choice(&[(1, "small"), (2, "middle"), (3, "large")])),
        Part::Low,
    ),
    part(
        vcp(PIP_PLACE, "pip", 0xEC, "OP_EC_PIPPBPSizeLocation", Kind::Choice(&[
            (1, "upper-right"),
            (2, "lower-right"),
            (3, "upper-left"),
            (4, "lower-left"),
        ])),
        Part::High,
    ),
    vcp(PIP_SWAP, "pip", 0xF6, "OP_F6_PIPPBPSwap", Kind::Action(1)),
    // ---- Picture
    vcp("brightness", "picture", 0x10, "OP_10_Luminance", FREE),
    vcp("contrast", "picture", 0x12, "OP_12_Contrast", FREE),
    vcp("sharpness", "picture", 0x87, "OP_87_Sharpness", FREE),
    vcp("picture-mode", "picture", 0xDC, "OP_DC_DisplayApplication", Kind::Choice(&[
        (0x00, "standard"),
        (0x01, "fps"),
        (0x03, "movie"),
        (0x04, "game-1"),
        (0x05, "game-2"),
        (0x06, "racing"),
        (0x07, "rts"),
        (0x08, "economy"),
        (0x0B, "low-blue"),
        (0x0E, "easy-read"),
        (0x11, "console"),
        (0x51, "illustrator"),
        (0x20, "hdr-off"),
        (0x21, "hdr-game"),
        (0x22, "hdr-movie"),
        (0x23, "hdr-vivid"),
        (0x24, "hdr-personal"),
        (0x30, "hdr-true-black"),
    ])),
    // The values are the program's `GetResetSmartImageValue`. It has none for
    // `hdr-true-black`, and for `hdr-movie` it gives 0x30, the one of
    // `standard`: here `hdr-movie` is 0x3C, the program's own name for it
    // (`Reset_SmartImageHDRMovie`), which the monitor lists.
    tpv("reset-picture-mode", "picture", 0x42, "EXT_OP_E2A0_42_FunctionReset", Kind::Command(&[
        (0x30, "standard"),
        (0x31, "fps"),
        (0x34, "movie"),
        (0x39, "game-1"),
        (0x3A, "game-2"),
        (0x32, "racing"),
        (0x33, "rts"),
        (0x37, "economy"),
        (0x35, "low-blue"),
        (0x36, "easy-read"),
        (0x3F, "console"),
        (0x40, "illustrator"),
        (0x3B, "hdr-game"),
        (0x3C, "hdr-movie"),
        (0x3D, "hdr-vivid"),
        (0x3E, "hdr-personal"),
    ])),
    vcp("gamma", "picture", 0x72, "OP_72_Gamma", Kind::Choice(&[
        (0x50, "1.8"),
        (0x64, "2.0"),
        (0x78, "2.2"),
        (0x8C, "2.4"),
        (0xA0, "2.6"),
    ])),
    vcp("smart-contrast", "picture", 0xF0, "OP_F0_SmartContrast", Kind::Choice(OFF_ON)),
    tpv("light-enhancement", "picture", 0x3D, "EXT_OP_E2A0_3D_LightEnhancement", levels(3)),
    tpv("color-enhancement", "picture", 0x3E, "EXT_OP_E2A0_3E_ColorEnhancement", levels(3)),
    vcp("scaling", "picture", 0x86, "OP_86_DisplayScaling", Kind::Choice(&[
        (0x01, "no-scaling"),
        (0x02, "max-image"),
        (0x12, "19-inch"),
        (0x13, "19-inch-wide"),
        (0x14, "22-inch-wide"),
        (0x15, "18.5-inch-wide"),
        (0x16, "19.5-inch-wide"),
        (0x17, "20-inch-wide"),
        (0x18, "21.5-inch-wide"),
        (0x19, "23-inch-wide"),
        (0x1A, "24-inch-wide"),
        (0x1B, "27-inch-wide"),
        (0x23, "aspect-4-to-3"),
    ])),
    vcp("overscan", "picture", 0xDA, "OP_DA_ScanMode", Kind::Choice(&[(0, "off"), (2, "on")])),
    // ---- Color
    vcp("color-preset", "color", 0x14, "OP_14_SelectColorPreset", Kind::Choice(&[
        (0x02, "native"),
        (0x04, "5000k"),
        (0x05, "6500k"),
        (0x06, "7500k"),
        (0x07, "8200k"),
        (0x08, "9300k"),
        (0x0A, "11500k"),
        (0x0B, "user"),
        (0x0D, "user-3"),
    ])),
    tpv("color-space", "color", 0x20, "EXT_OP_E2A0_20_ColorSpace", Kind::Choice(&[
        (0x02, "srgb"),
        (0x03, "adobe-rgb"),
        (0x04, "dci-p3"),
        (0x0F, "native"),
    ])),
    vcp("red-gain", "color", 0x16, "OP_16_VideoGainDriveRed", FREE),
    vcp("green-gain", "color", 0x18, "OP_18_VideoGainDriveGreen", FREE),
    vcp("blue-gain", "color", 0x1A, "OP_1A_VideoGainDriveBlue", FREE),
    vcp("red-black-level", "color", 0x6C, "OP_6C_Video__BlackLevelRed", FREE),
    vcp("green-black-level", "color", 0x6E, "OP_6E_Video__BlackLevelGreen", FREE),
    vcp("blue-black-level", "color", 0x70, "OP_70_Video__BlackLevelBlue", FREE),
    // ---- Game
    warn(
        tpv("adaptive-sync", "game", 0x40, "EXT_OP_E2A0_40_AdaptiveSync", Kind::Choice(OFF_ON)),
        PICTURE_BLINKS,
    ),
    tpv("low-input-lag", "game", 0x07, "EXT_OP_E2A0_07_LowInputLag", Kind::Choice(OFF_ON)),
    tpv("crosshair", "game", 0x04, "EXT_OP_E2A0_04_SmartCrosshair", Kind::Choice(&[
        (0, "off"),
        (1, "on"),
        (2, "smart"),
    ])),
    tpv("stark-shadow-boost", "game", 0x44, "EXT_OP_E2A0_44_StarkShadowBoost", levels(3)),
    tpv("sharp-shooter", "game", 0x06, "EXT_OP_E2A0_06_SharpShooter_Size", Kind::Choice(&[
        (0, "off"),
        (1, "1.0"),
        (2, "1.5"),
        (3, "2.0"),
    ])),
    tpv("sharp-shooter-place", "game", 0x25, "EXT_OP_E2A0_25_SharpShooter_Location", Kind::Choice(&[
        (0, "center"),
        (1, "top"),
    ])),
    tpv("smart-frame", "game", 0x08, "EXT_OP_E2A0_08_SmartFrame", Kind::Choice(OFF_ON)),
    tpv("smart-frame-size", "game", 0x09, "EXT_OP_E2A0_09_SmartFrameSize", Kind::Range { min: 1, max: Some(7) }),
    tpv("smart-frame-brightness", "game", 0x0A, "EXT_OP_E2A0_0A_SmartFrameBrightness", FREE),
    tpv("smart-frame-contrast", "game", 0x0B, "EXT_OP_E2A0_0B_SmartFrameContrast", FREE),
    tpv("smart-frame-horizontal", "game", 0x0C, "EXT_OP_E2A0_0C_SmartFrameHPosition", FREE),
    tpv("smart-frame-vertical", "game", 0x0D, "EXT_OP_E2A0_0D_SmartFrameVPosition", FREE),
    // ---- Sound
    vcp("volume", "sound", 0x62, "OP_62_AudioSpeakerVolume", FREE),
    vcp("mute", "sound", 0x8D, "OP_8D_AudioMute", Kind::Choice(&[(2, "off"), (1, "on")])),
    vcp(AUDIO_SOURCE, "sound", 0xE0, "OP_E0_AudioSource", Kind::Choice(&[
        (1, "hdmi-1"),
        (2, "hdmi-2"),
        (3, "displayport"),
        (5, "usb-c"),
    ])),
    tpv("audio-mode", "sound", 0x00, "EXT_OP_E2A0_00_AudioMode", Kind::Choice(&[
        (0x46, "off"),
        (0x47, "sports-racing"),
        (0x48, "rpg-adventure"),
        (0x49, "shooting-action"),
        (0x4A, "movie"),
        (0x4B, "music"),
    ])),
    // The band that `equalizer-gain` reads and changes.
    tpv("equalizer-band", "sound", 0x01, "EXT_OP_E2A0_01_AudioEQ", Kind::Choice(&[
        (0, "100hz"),
        (1, "300hz"),
        (2, "1khz"),
        (3, "3khz"),
        (4, "10khz"),
    ])),
    tpv("equalizer-gain", "sound", 0x39, "EXT_OP_E2A0_39_AudioEQGain", FREE),
    // ---- Light (Ambiglow)
    tpv("ambiglow", "light", 0x19, "EXT_OP_E2A0_19_AmbiglowLightMode", Kind::Choice(&[
        (0, "off"),
        (1, "follow-video"),
        (2, "follow-audio"),
        (3, "color-shift"),
        (4, "color-wave"),
        (5, "color-breathing"),
        (6, "starry-night"),
        (7, "static"),
    ])),
    tpv("ambiglow-color", "light", 0x1A, "EXT_OP_E2A0_1A_AmbiglowColors", Kind::Choice(&[
        (0x0, "rainbow"),
        (0x1, "white"),
        (0x2, "red"),
        (0x3, "rose"),
        (0x4, "magenta"),
        (0x5, "violet"),
        (0x6, "blue"),
        (0x7, "azure"),
        (0x8, "cyan"),
        (0x9, "aqua"),
        (0xA, "green"),
        (0xB, "pear"),
        (0xC, "yellow"),
        (0xD, "orange"),
    ])),
    tpv("ambiglow-zones", "light", 0x1B, "EXT_OP_E2A0_1B_AmbiglowLightPosition", Kind::Choice(&[
        (0, "all"),
        (2, "central"),
        (4, "three-sides"),
    ])),
    tpv("ambiglow-brightness", "light", 0x1C, "EXT_OP_E2A0_1C_AmbiglowLightBrightness", Kind::Choice(&[
        (0, "bright"),
        (1, "brighter"),
        (2, "brightest"),
    ])),
    tpv("ambiglow-speed", "light", 0x1D, "EXT_OP_E2A0_1D_AmbiglowLightSpeed", Kind::Choice(&[
        (0, "low"),
        (1, "normal"),
        (2, "high"),
    ])),
    tpv("ambiglow-reset", "light", 0x38, "EXT_OP_E2A0_38_AmbiglowSet", Kind::Action(1)),
    vcp("power-led", "light", 0xF2, "OP_F2_PowerLED", levels(4)),
    // ---- Menu of the monitor (OSD)
    vcp("menu-language", "menu", 0xCC, "OP_CC_OSDLanguage", Kind::Choice(&[
        (0x01, "chinese-traditional"),
        (0x02, "english"),
        (0x03, "french"),
        (0x04, "german"),
        (0x05, "italian"),
        (0x06, "japanese"),
        (0x07, "korean"),
        (0x08, "portuguese"),
        (0x09, "russian"),
        (0x0A, "spanish"),
        (0x0B, "swedish"),
        (0x0C, "turkish"),
        (0x0D, "chinese-simplified"),
        (0x0E, "portuguese-brazil"),
        (0x12, "czech"),
        (0x14, "dutch"),
        (0x16, "finnish"),
        (0x17, "greek"),
        (0x1A, "hungarian"),
        (0x1E, "polish"),
        (0x24, "ukrainian"),
    ])),
    tpv("menu-horizontal", "menu", 0x0E, "EXT_OP_E2A0_0E_OSDSettingHorizontal", FREE),
    tpv("menu-vertical", "menu", 0x0F, "EXT_OP_E2A0_0F_OSDSettingVertical", FREE),
    tpv("menu-transparency", "menu", 0x10, "EXT_OP_E2A0_10_OSDSettingTransparency", levels(4)),
    tpv("menu-timeout", "menu", 0x11, "EXT_OP_E2A0_11_OSDSettingTimeOut", Kind::Choice(&[
        (0, "5s"),
        (1, "10s"),
        (2, "20s"),
        (3, "30s"),
        (4, "60s"),
    ])),
    vcp("resolution-notice", "menu", 0xE9, "OP_E9_ResolutionNotifier", Kind::Choice(&[(0, "off"), (2, "on")])),
    warn(
        vcp("menu-lock", "menu", 0xCA, "OP_CA_OSD", Kind::Choice(&[(2, "off"), (1, "on")])),
        "with the menu locked, the buttons of the monitor cannot change the input: if no computer can reach the monitor then, nothing can",
    ),
    // ---- Power
    warn(
        vcp("power", "power", 0xD6, "OP_D6_PowerMode", Kind::Choice(&[(1, "on"), (4, "off"), (5, "hard-off")])),
        "off takes the picture away; the monitor may not hear this computer again until its power button is pressed, and after hard-off it does not",
    ),
    tpv("smart-power", "power", 0x16, "EXT_OP_E2A0_16_SmartPower", Kind::Choice(OFF_ON)),
    warn(
        vcp("factory-reset", "power", 0x04, "OP_04_RestoreFactoryDefaults", Kind::Action(1)),
        "every setting of the monitor goes back to the factory's, the KVM and the input ones too",
    ),
    // ---- Care of the OLED panel
    tpv("pixel-orbiting", "panel", 0x34, "EXT_OP_E2A0_34_PixelOrbiting", Kind::Choice(&[
        (0, "off"),
        (2, "slow"),
        (3, "normal"),
        (4, "fast"),
    ])),
    tpv("screen-saver", "panel", 0x35, "EXT_OP_E2A0_35_ScreenSaver", Kind::Choice(&[
        (0, "off"),
        (2, "slow"),
        (3, "fast"),
    ])),
    tpv("logo-protection", "panel", 0x48, "EXT_OP_E2A0_48_MultiLogoProtection", levels(2)),
    tpv("boundary-dimmer", "panel", 0x49, "EXT_OP_E2A0_49_BoundaryDimmer", levels(3)),
    tpv("taskbar-dimmer", "panel", 0x4A, "EXT_OP_E2A0_4A_TaskbarDimmer", levels(3)),
    tpv("thermal-protection", "panel", 0x4B, "EXT_OP_E2A0_4B_ThermalProtection", Kind::Choice(OFF_ON)),
    tpv("refresh-warning", "panel", 0x43, "EXT_OP_E2A0_43_AutoWarning", Kind::Choice(OFF_ON)),
    warn(
        tpv("pixel-refresh", "panel", 0x36, "EXT_OP_E2A0_36_PixelRefresh", Kind::Action(1)),
        "the monitor turns its picture off for some minutes and must keep its power until it ends",
    ),
    tpv("pixel-refresh-count", "panel", 0x54, "EXT_OP_E2A0_54_PixelRefreshCounts", Kind::Info),
    // Hours: the program joins two codes, the upper 16 bits and the lower. It
    // does the same for the working time of the panel (`4D`, `4E`), which is
    // not here: this monitor does not answer for `4E` (it repeats its last
    // answer), so the sum means nothing.
    tpv(
        "hours-since-pixel-refresh",
        "panel",
        0x51,
        "EXT_OP_E2A0_51_OLEDInfoTimeAfterPixelRefreshL",
        Kind::Wide(Code::Tpv(0x50)),
    ),
    // The program names this code and does not read it. The monitor gives 59 as
    // its maximum, and it grew by one each minute while it was watched.
    tpv(
        "minutes-since-pixel-refresh",
        "panel",
        0x53,
        "EXT_OP_E2A0_53_OLEDInfoTimeAfterPixelRefreshM",
        Kind::Info,
    ),
];

pub fn find(name: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|setting| setting.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_name_and_each_code_is_in_the_table_once() {
        for (index, setting) in SETTINGS.iter().enumerate() {
            for other in &SETTINGS[index + 1..] {
                assert_ne!(setting.name, other.name);
                assert_ne!((setting.code, setting.part), (other.code, other.part), "{} and {}", setting.name, other.name);
            }
        }
    }

    /// The values that the monitor lists for a code in `evidence/capabilities.txt`.
    fn listed(code: Code) -> Option<Vec<u16>> {
        let all = include_str!("evidence/capabilities.txt");
        let vcp = &all[all.find("vcp(").unwrap() + 4..];
        let key = match code {
            Code::Vcp(code) => format!("{code:02X}"),
            Code::Tpv(code) => format!("E2A0{code:02X}"),
        };
        // The codes of the list, at depth 0; a group in brackets belongs to the code before it.
        let (mut depth, mut token, mut found) = (0, String::new(), None::<Vec<u16>>);
        for symbol in vcp.chars() {
            match symbol {
                '(' => {
                    depth += 1;
                    if depth == 1 && token == key {
                        found = Some(Vec::new());
                    }
                    token.clear();
                }
                ')' | ' ' => {
                    if depth == 0 && token == key {
                        return Some(Vec::new());
                    }
                    if depth == 1 && !token.is_empty() {
                        if let Some(values) = found.as_mut() {
                            values.push(u16::from_str_radix(&token, 16).unwrap());
                        }
                    }
                    token.clear();
                    if symbol == ')' {
                        if depth == 1 && found.is_some() {
                            return found;
                        }
                        if depth == 0 {
                            return None;
                        }
                        depth -= 1;
                    }
                }
                _ => token.push(symbol),
            }
        }
        None
    }

    #[test]
    fn the_monitor_lists_each_code_and_each_value_of_the_table() {
        for setting in SETTINGS {
            let values = listed(setting.code).unwrap_or_else(|| panic!("{} is not in the capability list", setting.name));
            let allowed = |value: u16| assert!(values.contains(&value), "{}: {value:#x} is not listed", setting.name);
            if let Kind::Wide(high) = setting.kind {
                assert!(listed(high).is_some(), "the upper code of {} is not in the capability list", setting.name);
            }
            // A code without a list of values: the monitor names the code and no more.
            // So it is for the mode of the second picture; its values follow from
            // `F7(42 ...)`, which the program reads as "PIP and one PBP". The places
            // are the upper byte of `EC`, and the list has the lower one only.
            if values.is_empty() || setting.name == PIP_PLACE {
                continue;
            }
            match &setting.kind {
                Kind::Choice(choices) | Kind::Command(choices) => choices.iter().for_each(|(value, _)| allowed(*value)),
                Kind::Action(value) => allowed(*value),
                Kind::Range { min, max: Some(max) } => (*min..=*max).for_each(allowed),
                _ => {}
            }
        }
    }

    #[test]
    fn a_word_becomes_its_value_and_a_wrong_one_is_refused() {
        let no_maximum = || -> std::io::Result<u16> { panic!("the table has the maximum") };
        let kvm = find(KVM).unwrap();
        assert_eq!(kvm.value("usb-up", no_maximum).unwrap(), 2);
        assert_eq!(kvm.word(1), "usb-c");
        assert!(kvm.value("hdmi", no_maximum).is_err());
        let brightness = find("brightness").unwrap();
        assert_eq!(brightness.value("40", || Ok(100)).unwrap(), 40);
        assert!(brightness.value("101", || Ok(100)).is_err());
        assert!(find("smart-frame-size").unwrap().value("0", no_maximum).is_err());
        assert!(find("pixel-refresh-count").unwrap().value("1", no_maximum).is_err());
        assert!(find("hours-since-pixel-refresh").unwrap().value("1", no_maximum).is_err());
        assert_eq!(find("reset-picture-mode").unwrap().value("hdr-vivid", no_maximum).unwrap(), 0x3D);
        assert_eq!(find("pixel-refresh").unwrap().value("run", no_maximum).unwrap(), 1);
    }
}

//! 参照: 原版device-env.ts::deviceEnvFor、ACS CodePage/NVT5250。
//! 20261114-native-base-supportのacs-evidence.jsonに合成2経路の確認値を記録。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceEnv {
    pub kbd_type: &'static str,
    pub code_page: u32,
    pub char_set: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KatakanaVariant {
    Katakana,
    KatakanaEx,
}

/// 装置へ申告する属性を返す。未知のCCSIDは申告せず、codecのaliasへ正規化しない。
pub fn device_env_for(ccsid: u32, variant: Option<KatakanaVariant>) -> Option<DeviceEnv> {
    let (kbd_type, code_page, char_set) = match ccsid {
        37 => ("USB", 37, 697),
        273 => ("AGB", 273, 697),
        930 | 5026 => ("JKB", 290, 1172),
        939 => ("JPB", 1027, 1172),
        5035 | 931 => ("JEB", 1027, 1172),
        1399 => ("JPE", 1027, 32000),
        _ => return None,
    };
    Some(DeviceEnv {
        kbd_type,
        code_page,
        // Katakanaは930の選択肢。legacy aliasの5026には適用しない原版の境界。
        char_set: if ccsid == 930 && variant == Some(KatakanaVariant::Katakana) {
            332
        } else {
            char_set
        },
    })
}

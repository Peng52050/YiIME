//! 注音键盘布局（大千、倚天 41、倚天 26、许氏、IBM、精业）。

/// 台湾主流注音键盘布局。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ZhuyinKeyboard {
    /// 大千（标准）键盘。
    #[default]
    Daqian,
    /// 倚天 41 键键盘。
    Eten,
    /// 倚天 26 键键盘。
    Eten26,
    /// 许氏 26 键键盘。
    Hsu,
    /// IBM 键盘。
    Ibm,
    /// 精业键盘。
    GinYieh,
}

impl ZhuyinKeyboard {
    /// 按配置名解析注音键盘布局（大小写不敏感）。
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "daqian" | "standard" => Some(Self::Daqian),
            "eten" | "et41" => Some(Self::Eten),
            "eten26" | "et26" => Some(Self::Eten26),
            "hsu" => Some(Self::Hsu),
            "ibm" => Some(Self::Ibm),
            "ginyieh" | "gin-yieh" => Some(Self::GinYieh),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Component {
    Initial(char),
    Medial(char),
    Final(char),
    Tone(u8, char),
}

impl Component {
    pub fn is_tone(&self) -> bool {
        matches!(self, Component::Tone(_, _))
    }

    pub fn display_char(&self) -> char {
        match self {
            Component::Initial(c) => *c,
            Component::Medial(c) => *c,
            Component::Final(c) => *c,
            Component::Tone(_, c) => *c,
        }
    }
}

/// 解析大千鍵盤的 ASCII 按鍵，轉為注音符號組件。
pub fn map_key(key: char) -> Option<Component> {
    map_key_for(ZhuyinKeyboard::Daqian, key)
}

/// 按指定注音鍵盤布局解析 ASCII 按鍵，轉為注音符號組件。
pub fn map_key_for(layout: ZhuyinKeyboard, key: char) -> Option<Component> {
    match layout {
        ZhuyinKeyboard::Daqian => map_daqian(key),
        ZhuyinKeyboard::Eten => map_eten(key),
        ZhuyinKeyboard::Eten26 => map_eten26(key),
        ZhuyinKeyboard::Hsu => map_hsu(key),
        ZhuyinKeyboard::Ibm => map_ibm(key),
        ZhuyinKeyboard::GinYieh => map_gin_yieh(key),
    }
}

fn map_daqian(key: char) -> Option<Component> {
    match key {
        // 聲母 (Initials)
        '1' => Some(Component::Initial('ㄅ')),
        'q' => Some(Component::Initial('ㄆ')),
        'a' => Some(Component::Initial('ㄇ')),
        'z' => Some(Component::Initial('ㄈ')),
        '2' => Some(Component::Initial('ㄉ')),
        'w' => Some(Component::Initial('ㄊ')),
        's' => Some(Component::Initial('ㄋ')),
        'x' => Some(Component::Initial('ㄌ')),
        'e' => Some(Component::Initial('ㄍ')),
        'd' => Some(Component::Initial('ㄎ')),
        'c' => Some(Component::Initial('ㄏ')),
        'r' => Some(Component::Initial('ㄐ')),
        'f' => Some(Component::Initial('ㄑ')),
        'v' => Some(Component::Initial('ㄒ')),
        '5' => Some(Component::Initial('ㄓ')),
        't' => Some(Component::Initial('ㄔ')),
        'g' => Some(Component::Initial('ㄕ')),
        'b' => Some(Component::Initial('ㄖ')),
        'y' => Some(Component::Initial('ㄗ')),
        'h' => Some(Component::Initial('ㄘ')),
        'n' => Some(Component::Initial('ㄙ')),

        // 介音 (Medials)
        'u' => Some(Component::Medial('ㄧ')),
        'j' => Some(Component::Medial('ㄨ')),
        'm' => Some(Component::Medial('ㄩ')),

        // 韻母 (Finals)
        '8' => Some(Component::Final('ㄚ')),
        'i' => Some(Component::Final('ㄛ')),
        'k' => Some(Component::Final('ㄜ')),
        ',' => Some(Component::Final('ㄝ')),
        '9' => Some(Component::Final('ㄞ')),
        'o' => Some(Component::Final('ㄟ')),
        'l' => Some(Component::Final('ㄠ')),
        '.' => Some(Component::Final('ㄡ')),
        '0' => Some(Component::Final('ㄢ')),
        'p' => Some(Component::Final('ㄣ')),
        ';' => Some(Component::Final('ㄤ')),
        '/' => Some(Component::Final('ㄥ')),
        '-' => Some(Component::Final('ㄦ')),

        // 聲調 (Tones)
        ' ' => Some(Component::Tone(1, ' ')), // 第一聲預設為空白不顯示，或依需求處理
        '6' => Some(Component::Tone(2, 'ˊ')),
        '3' => Some(Component::Tone(3, 'ˇ')),
        '4' => Some(Component::Tone(4, 'ˋ')),
        '7' => Some(Component::Tone(5, '˙')),

        _ => None,
    }
}

/// 倚天 41 鍵布局。
fn map_eten(key: char) -> Option<Component> {
    match key {
        // 聲母 (Initials)
        'b' => Some(Component::Initial('ㄅ')),
        'p' => Some(Component::Initial('ㄆ')),
        'm' => Some(Component::Initial('ㄇ')),
        'f' => Some(Component::Initial('ㄈ')),
        'd' => Some(Component::Initial('ㄉ')),
        't' => Some(Component::Initial('ㄊ')),
        'n' => Some(Component::Initial('ㄋ')),
        'l' => Some(Component::Initial('ㄌ')),
        'v' => Some(Component::Initial('ㄍ')),
        'k' => Some(Component::Initial('ㄎ')),
        'h' => Some(Component::Initial('ㄏ')),
        'g' => Some(Component::Initial('ㄐ')),
        '7' => Some(Component::Initial('ㄑ')),
        'c' => Some(Component::Initial('ㄒ')),
        ',' => Some(Component::Initial('ㄓ')),
        '.' => Some(Component::Initial('ㄔ')),
        '/' => Some(Component::Initial('ㄕ')),
        'j' => Some(Component::Initial('ㄖ')),
        ';' => Some(Component::Initial('ㄗ')),
        '\'' => Some(Component::Initial('ㄘ')),
        's' => Some(Component::Initial('ㄙ')),

        // 介音 (Medials)
        'e' => Some(Component::Medial('ㄧ')),
        'x' => Some(Component::Medial('ㄨ')),
        'u' => Some(Component::Medial('ㄩ')),

        // 韻母 (Finals)
        'a' => Some(Component::Final('ㄚ')),
        'o' => Some(Component::Final('ㄛ')),
        'r' => Some(Component::Final('ㄜ')),
        'w' => Some(Component::Final('ㄝ')),
        'i' => Some(Component::Final('ㄞ')),
        'q' => Some(Component::Final('ㄟ')),
        'z' => Some(Component::Final('ㄠ')),
        'y' => Some(Component::Final('ㄡ')),
        '8' => Some(Component::Final('ㄢ')),
        '9' => Some(Component::Final('ㄣ')),
        '0' => Some(Component::Final('ㄤ')),
        '-' => Some(Component::Final('ㄥ')),
        '=' => Some(Component::Final('ㄦ')),

        // 聲調 (Tones)
        ' ' => Some(Component::Tone(1, ' ')),
        '2' => Some(Component::Tone(2, 'ˊ')),
        '3' => Some(Component::Tone(3, 'ˇ')),
        '4' => Some(Component::Tone(4, 'ˋ')),
        '1' => Some(Component::Tone(5, '˙')),

        _ => None,
    }
}

/// 倚天 26 鍵布局（單字元無歧義映射）。
fn map_eten26(key: char) -> Option<Component> {
    match key {
        // 聲母 (Initials)
        'b' => Some(Component::Initial('ㄅ')),
        'p' => Some(Component::Initial('ㄆ')),
        'm' => Some(Component::Initial('ㄇ')),
        'f' => Some(Component::Initial('ㄈ')),
        'd' => Some(Component::Initial('ㄉ')),
        't' => Some(Component::Initial('ㄊ')),
        'n' => Some(Component::Initial('ㄋ')),
        'l' => Some(Component::Initial('ㄌ')),
        'v' => Some(Component::Initial('ㄍ')),
        'k' => Some(Component::Initial('ㄎ')),
        'h' => Some(Component::Initial('ㄏ')),
        'g' => Some(Component::Initial('ㄐ')),
        'c' => Some(Component::Initial('ㄑ')),
        's' => Some(Component::Initial('ㄙ')),
        'q' => Some(Component::Initial('ㄓ')),
        'w' => Some(Component::Initial('ㄔ')),
        'j' => Some(Component::Initial('ㄖ')),
        'z' => Some(Component::Initial('ㄗ')),

        // 介音 (Medials)
        'e' => Some(Component::Medial('ㄧ')),
        'x' => Some(Component::Medial('ㄨ')),
        'u' => Some(Component::Medial('ㄩ')),

        // 韻母 (Finals)
        'a' => Some(Component::Final('ㄚ')),
        'o' => Some(Component::Final('ㄛ')),
        'r' => Some(Component::Final('ㄜ')),
        'i' => Some(Component::Final('ㄞ')),
        'y' => Some(Component::Final('ㄡ')),

        // 聲調 (Tones)
        ' ' => Some(Component::Tone(1, ' ')),
        '2' => Some(Component::Tone(2, 'ˊ')),
        '3' => Some(Component::Tone(3, 'ˇ')),
        '4' => Some(Component::Tone(4, 'ˋ')),
        '1' => Some(Component::Tone(5, '˙')),

        _ => None,
    }
}

/// 許氏 26 鍵布局（單字元無歧義映射）。
fn map_hsu(key: char) -> Option<Component> {
    match key {
        // 聲母 (Initials)
        'b' => Some(Component::Initial('ㄅ')),
        'p' => Some(Component::Initial('ㄆ')),
        'm' => Some(Component::Initial('ㄇ')),
        'f' => Some(Component::Initial('ㄈ')),
        'd' => Some(Component::Initial('ㄉ')),
        't' => Some(Component::Initial('ㄊ')),
        'n' => Some(Component::Initial('ㄋ')),
        'l' => Some(Component::Initial('ㄌ')),
        'g' => Some(Component::Initial('ㄍ')),
        'k' => Some(Component::Initial('ㄎ')),
        'h' => Some(Component::Initial('ㄏ')),
        'j' => Some(Component::Initial('ㄐ')),
        'v' => Some(Component::Initial('ㄑ')),
        'c' => Some(Component::Initial('ㄒ')),
        'r' => Some(Component::Initial('ㄖ')),
        'z' => Some(Component::Initial('ㄗ')),
        's' => Some(Component::Initial('ㄙ')),

        // 介音 (Medials)
        'e' => Some(Component::Medial('ㄧ')),
        'x' => Some(Component::Medial('ㄨ')),
        'u' => Some(Component::Medial('ㄩ')),

        // 韻母 (Finals)
        'y' => Some(Component::Final('ㄚ')),
        'o' => Some(Component::Final('ㄛ')),
        'a' => Some(Component::Final('ㄜ')),
        'w' => Some(Component::Final('ㄝ')),
        'i' => Some(Component::Final('ㄞ')),
        'q' => Some(Component::Final('ㄟ')),

        // 聲調 (Tones)
        ' ' => Some(Component::Tone(1, ' ')),
        '2' => Some(Component::Tone(2, 'ˊ')),
        '3' => Some(Component::Tone(3, 'ˇ')),
        '4' => Some(Component::Tone(4, 'ˋ')),
        '1' => Some(Component::Tone(5, '˙')),

        _ => None,
    }
}

/// IBM 鍵盤布局。
fn map_ibm(key: char) -> Option<Component> {
    match key {
        // 聲母 (Initials)
        '1' => Some(Component::Initial('ㄅ')),
        '2' => Some(Component::Initial('ㄆ')),
        '3' => Some(Component::Initial('ㄇ')),
        '4' => Some(Component::Initial('ㄈ')),
        '5' => Some(Component::Initial('ㄉ')),
        '6' => Some(Component::Initial('ㄊ')),
        '7' => Some(Component::Initial('ㄋ')),
        '8' => Some(Component::Initial('ㄌ')),
        '9' => Some(Component::Initial('ㄍ')),
        '0' => Some(Component::Initial('ㄎ')),
        '-' => Some(Component::Initial('ㄏ')),
        'q' => Some(Component::Initial('ㄐ')),
        'w' => Some(Component::Initial('ㄑ')),
        'e' => Some(Component::Initial('ㄒ')),
        'r' => Some(Component::Initial('ㄓ')),
        't' => Some(Component::Initial('ㄔ')),
        'y' => Some(Component::Initial('ㄕ')),
        'u' => Some(Component::Initial('ㄖ')),
        'i' => Some(Component::Initial('ㄗ')),
        'o' => Some(Component::Initial('ㄘ')),
        'p' => Some(Component::Initial('ㄙ')),

        // 介音 (Medials)
        'a' => Some(Component::Medial('ㄧ')),
        's' => Some(Component::Medial('ㄨ')),
        'd' => Some(Component::Medial('ㄩ')),

        // 韻母 (Finals)
        'f' => Some(Component::Final('ㄚ')),
        'g' => Some(Component::Final('ㄛ')),
        'h' => Some(Component::Final('ㄜ')),
        'j' => Some(Component::Final('ㄝ')),
        'k' => Some(Component::Final('ㄞ')),
        'l' => Some(Component::Final('ㄟ')),
        ';' => Some(Component::Final('ㄠ')),
        'z' => Some(Component::Final('ㄡ')),
        'x' => Some(Component::Final('ㄢ')),
        'c' => Some(Component::Final('ㄣ')),
        'v' => Some(Component::Final('ㄤ')),
        'b' => Some(Component::Final('ㄥ')),
        'n' => Some(Component::Final('ㄦ')),

        // 聲調 (Tones)
        ' ' => Some(Component::Tone(1, ' ')),
        'm' => Some(Component::Tone(2, 'ˊ')),
        ',' => Some(Component::Tone(3, 'ˇ')),
        '.' => Some(Component::Tone(4, 'ˋ')),
        '/' => Some(Component::Tone(5, '˙')),

        _ => None,
    }
}

/// 精業鍵盤布局。
fn map_gin_yieh(key: char) -> Option<Component> {
    match key {
        // 聲母 (Initials)
        '2' => Some(Component::Initial('ㄅ')),
        'w' => Some(Component::Initial('ㄆ')),
        's' => Some(Component::Initial('ㄇ')),
        'x' => Some(Component::Initial('ㄈ')),
        '3' => Some(Component::Initial('ㄉ')),
        'e' => Some(Component::Initial('ㄊ')),
        'd' => Some(Component::Initial('ㄋ')),
        'c' => Some(Component::Initial('ㄌ')),
        'r' => Some(Component::Initial('ㄍ')),
        'f' => Some(Component::Initial('ㄎ')),
        'v' => Some(Component::Initial('ㄏ')),
        't' => Some(Component::Initial('ㄐ')),
        'g' => Some(Component::Initial('ㄑ')),
        'b' => Some(Component::Initial('ㄒ')),
        '6' => Some(Component::Initial('ㄓ')),
        'y' => Some(Component::Initial('ㄔ')),
        'h' => Some(Component::Initial('ㄕ')),
        'n' => Some(Component::Initial('ㄖ')),
        'u' => Some(Component::Initial('ㄗ')),
        'j' => Some(Component::Initial('ㄘ')),
        'm' => Some(Component::Initial('ㄙ')),

        // 介音 (Medials)
        '8' => Some(Component::Medial('ㄧ')),
        'i' => Some(Component::Medial('ㄨ')),
        'k' => Some(Component::Medial('ㄩ')),

        // 韻母 (Finals)
        '9' => Some(Component::Final('ㄚ')),
        'o' => Some(Component::Final('ㄛ')),
        'l' => Some(Component::Final('ㄜ')),
        '.' => Some(Component::Final('ㄝ')),
        '0' => Some(Component::Final('ㄞ')),
        'p' => Some(Component::Final('ㄟ')),
        ';' => Some(Component::Final('ㄠ')),
        '/' => Some(Component::Final('ㄡ')),
        '-' => Some(Component::Final('ㄢ')),
        '[' => Some(Component::Final('ㄣ')),
        '\'' => Some(Component::Final('ㄤ')),
        '=' => Some(Component::Final('ㄥ')),
        ']' => Some(Component::Final('ㄦ')),

        // 聲調 (Tones)
        ' ' => Some(Component::Tone(1, ' ')),
        'q' => Some(Component::Tone(2, 'ˊ')),
        'a' => Some(Component::Tone(3, 'ˇ')),
        'z' => Some(Component::Tone(4, 'ˋ')),
        '1' => Some(Component::Tone(5, '˙')),

        _ => None,
    }
}

/// 大千注音下按 `Ctrl + 標點` 輸出的標點（`, . ; / -` 被注音韻母佔用，#397）。
/// 中文全角標點開著時輸出全角，關著時輸出對應半角字元。
pub fn punctuation_for(key: char, full_width: bool) -> Option<&'static str> {
    Some(match (key, full_width) {
        (',', true) => "，",
        (',', false) => ",",
        ('.', true) => "。",
        ('.', false) => ".",
        (';', true) => "；",
        (';', false) => ";",
        ('/', true) | ('\'', true) => "、",
        ('/', false) => "/",
        ('\'', false) => "'",
        ('-', true) => "——",
        ('-', false) => "-",
        _ => return None,
    })
}

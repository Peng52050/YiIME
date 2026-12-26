//! 表驱动 6 级键位所有权编译器（`CompiledKeymap`，对齐 `WAX.1`）：
//! 严格按 `L0（全局逃生） > L1（子模式独占） > L2（方案核心编码键） > L3（引导分隔） > L4（翻页选重） > L5（标点透传）`
//! 编译生成 `[KeyAction; 128]` ASCII 查找表与空缓冲 `u128` 吃键位图（供 TSF 共享内存直读），
//! 从类型与数据结构上保证任何翻页、二三选、以词定字绝不抢占方案核心编码键。

/// 键位所有权层级（数值越小优先级越高）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum KeyLayer {
    Escape = 0,
    SubMode = 1,
    CodeInput = 2,
    Guide = 3,
    Navigation = 4,
    Punctuation = 5,
}

/// ASCII 按键经 6 级编译器仲裁后的唯一归属动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyAction {
    #[default]
    Unbound,
    CodeInput,
    ReverseStart,
    AuxTrigger,
    Separator,
    SymbolGuide,
    WordMake,
    PagePrev,
    PageNext,
    SelectSecond,
    SelectThird,
    PickCharFirst,
    PickCharLast,
    PunctCommit,
}

/// 编译期输入：方案家族、核心编码扩展键、引导与选重配置。
#[derive(Debug, Clone, Default)]
pub struct KeymapSpec {
    pub scheme_label: String,
    pub code_keys: Vec<char>,
    pub reverse_starts: Vec<char>,
    pub aux_trigger: Option<char>,
    pub separator: Option<char>,
    pub symbol_guide: Option<char>,
    pub word_make: Option<char>,
    pub page_keys: Option<(char, char)>,
    pub extra_page_keys: Vec<(char, char)>,
    pub select_second: Option<char>,
    pub select_third: Option<char>,
    pub pick_char_pair: Option<(char, char)>,
    pub punct_commits: bool,
}

/// 不可变表驱动按键映射（切方案仅原子替换 `Arc<CompiledKeymap>`）。
#[derive(Debug, Clone)]
pub struct CompiledKeymap {
    ascii: [KeyAction; 128],
    eat_bitmap_lo: u64,
    eat_bitmap_hi: u64,
    notices: Vec<String>,
}

impl Default for CompiledKeymap {
    fn default() -> Self {
        Self::compile(&KeymapSpec::default())
    }
}

impl CompiledKeymap {
    pub fn compile(spec: &KeymapSpec) -> Self {
        let mut ascii = [KeyAction::Unbound; 128];
        let mut eat_bitmap_lo = 0u64;
        let mut eat_bitmap_hi = 0u64;
        let mut notices = Vec::new();

        let mark_eat = |c: char, lo: &mut u64, hi: &mut u64| {
            if c.is_ascii() {
                let b = c as u32;
                if b < 64 {
                    *lo |= 1u64 << b;
                } else {
                    *hi |= 1u64 << (b - 64);
                }
            }
        };

        // L2: 核心编码键最高业务优先级（a-z 与扩展键）。
        for c in 'a'..='z' {
            ascii[c as usize] = KeyAction::CodeInput;
            mark_eat(c, &mut eat_bitmap_lo, &mut eat_bitmap_hi);
        }
        for &c in &spec.code_keys {
            if c.is_ascii() {
                ascii[c as usize] = KeyAction::CodeInput;
                mark_eat(c, &mut eat_bitmap_lo, &mut eat_bitmap_hi);
            }
        }

        // L3: 引导与分隔键（若首键与 L2 重叠则记录前瞻提示，不覆盖 L2）。
        for &c in &spec.reverse_starts {
            if !c.is_ascii() {
                continue;
            }
            if ascii[c as usize] == KeyAction::CodeInput {
                notices.push(format!(
                    "方案「{}」的编码键与反查起手「{c}」重叠，已启用前瞻待定与无损回退",
                    spec.scheme_label
                ));
            } else if ascii[c as usize] == KeyAction::Unbound {
                ascii[c as usize] = KeyAction::ReverseStart;
                mark_eat(c, &mut eat_bitmap_lo, &mut eat_bitmap_hi);
            }
        }
        for (opt, act, label) in [
            (spec.aux_trigger, KeyAction::AuxTrigger, "辅码触发"),
            (spec.separator, KeyAction::Separator, "隔音/分隔"),
            (spec.symbol_guide, KeyAction::SymbolGuide, "符号引导"),
            (spec.word_make, KeyAction::WordMake, "引导造词"),
        ] {
            if let Some(c) = opt
                && c.is_ascii()
            {
                if ascii[c as usize] == KeyAction::CodeInput {
                    notices.push(format!(
                        "方案「{}」编码键优先占用「{c}」，已自动挂起{label}",
                        spec.scheme_label
                    ));
                } else if ascii[c as usize] == KeyAction::Unbound {
                    ascii[c as usize] = act;
                    if matches!(act, KeyAction::SymbolGuide | KeyAction::WordMake) {
                        mark_eat(c, &mut eat_bitmap_lo, &mut eat_bitmap_hi);
                    }
                }
            }
        }

        // L4: 翻页、二三选与以词定字（严禁抢占 L2/L3）。
        if let Some((prev, next)) = spec.page_keys {
            for (c, act, name) in [
                (prev, KeyAction::PagePrev, "上一页"),
                (next, KeyAction::PageNext, "下一页"),
            ] {
                if c.is_ascii() {
                    if ascii[c as usize] == KeyAction::CodeInput {
                        notices.push(format!(
                            "方案「{}」编码键占用「{c}」，已自动让渡{name}键",
                            spec.scheme_label
                        ));
                    } else if ascii[c as usize] == KeyAction::Unbound {
                        ascii[c as usize] = act;
                    }
                }
            }
        }
        for &(prev, next) in &spec.extra_page_keys {
            for (c, act) in [(prev, KeyAction::PagePrev), (next, KeyAction::PageNext)] {
                if c.is_ascii() && ascii[c as usize] == KeyAction::Unbound {
                    ascii[c as usize] = act;
                }
            }
        }
        for (opt, act, label) in [
            (spec.select_second, KeyAction::SelectSecond, "二选快捷键"),
            (spec.select_third, KeyAction::SelectThird, "三选快捷键"),
        ] {
            if let Some(c) = opt
                && c.is_ascii()
            {
                if ascii[c as usize] != KeyAction::Unbound {
                    notices.push(format!(
                        "方案「{}」已有更高优先级占用「{c}」，已自动挂起{label}",
                        spec.scheme_label
                    ));
                } else {
                    ascii[c as usize] = act;
                }
            }
        }
        if let Some((first, last)) = spec.pick_char_pair {
            for (c, act, label) in [
                (first, KeyAction::PickCharFirst, "以词定字(首)"),
                (last, KeyAction::PickCharLast, "以词定字(尾)"),
            ] {
                if c.is_ascii() {
                    if ascii[c as usize] != KeyAction::Unbound {
                        notices.push(format!(
                            "方案「{}」已有更高优先级占用「{c}」，已自动挂起{label}",
                            spec.scheme_label
                        ));
                    } else {
                        ascii[c as usize] = act;
                    }
                }
            }
        }

        // L5: 标点顶屏标识（供运行时参考）。
        if spec.punct_commits {
            for c in [',', '.', '?', '!'] {
                if ascii[c as usize] == KeyAction::Unbound {
                    ascii[c as usize] = KeyAction::PunctCommit;
                }
            }
        }

        Self {
            ascii,
            eat_bitmap_lo,
            eat_bitmap_hi,
            notices,
        }
    }

    #[inline]
    pub fn action_for(&self, c: char) -> KeyAction {
        if c.is_ascii() {
            self.ascii[c as usize]
        } else {
            KeyAction::Unbound
        }
    }

    #[inline]
    pub fn eats_ascii(&self, c: char) -> bool {
        if !c.is_ascii() {
            return false;
        }
        let b = c as u32;
        if b < 64 {
            (self.eat_bitmap_lo & (1u64 << b)) != 0
        } else {
            (self.eat_bitmap_hi & (1u64 << (b - 64))) != 0
        }
    }

    #[inline]
    pub fn eat_bitmap(&self) -> (u64, u64) {
        (self.eat_bitmap_lo, self.eat_bitmap_hi)
    }

    pub fn notices(&self) -> &[String] {
        &self.notices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wax1_code_keys_override_paging_and_quick_select_with_notices() {
        let spec = KeymapSpec {
            scheme_label: "30键顶功".to_owned(),
            code_keys: vec![';', '\'', ',', '.', '`'],
            reverse_starts: vec!['`'],
            aux_trigger: Some(';'),
            page_keys: Some((',', '.')),
            extra_page_keys: vec![('-', '=')],
            select_second: Some(';'),
            select_third: Some('\''),
            pick_char_pair: Some(('[', ']')),
            punct_commits: true,
            ..KeymapSpec::default()
        };
        let km = CompiledKeymap::compile(&spec);
        assert_eq!(km.action_for(';'), KeyAction::CodeInput);
        assert_eq!(km.action_for(','), KeyAction::CodeInput);
        assert_eq!(km.action_for('.'), KeyAction::CodeInput);
        assert_eq!(km.action_for('`'), KeyAction::CodeInput);
        assert_eq!(km.action_for('-'), KeyAction::PagePrev);
        assert_eq!(km.action_for('='), KeyAction::PageNext);
        assert_eq!(km.action_for('['), KeyAction::PickCharFirst);
        assert_eq!(km.action_for(']'), KeyAction::PickCharLast);
        assert!(km.eats_ascii('a'));
        assert!(km.eats_ascii(';'));
        assert!(!km.notices().is_empty());
    }

    #[test]
    fn wbi8_disabled_reverse_clears_eat_bitmap_and_uppercase_prefix_sets_bit() {
        let km_off = CompiledKeymap::compile(&KeymapSpec::default());
        assert!(!km_off.eats_ascii('`'));
        assert!(!km_off.eats_ascii('Y'));

        let km_upper = CompiledKeymap::compile(&KeymapSpec {
            reverse_starts: vec!['Y', '`'],
            ..KeymapSpec::default()
        });
        assert!(km_upper.eats_ascii('Y'));
        assert!(km_upper.eats_ascii('`'));
    }
}

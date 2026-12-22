//! 提交后联想候选取舍策略（净室实现）：
//! - 动态相对阈值：`min(min_prob, best_prob * relative_ratio)`（避免低置信上下文下整页空白）；
//! - 标点限流：每页最多保留 `max_marks_per_page` 个标点（且不超过页容量一半），并按全/半角标点态自动映射。

/// 单条联想候选。
#[derive(Debug, Clone, PartialEq)]
pub struct NextWordCandidate {
    pub text: String,
    pub prob: f32,
    pub is_punctuation: bool,
}

/// 过滤并限流一页联想候选。
pub fn filter_next_words(
    raw: Vec<NextWordCandidate>,
    page_size: usize,
    min_prob: f32,
    relative_ratio: f32,
    max_marks_per_page: usize,
) -> Vec<NextWordCandidate> {
    if raw.is_empty() || page_size == 0 {
        return Vec::new();
    }
    let best_word_prob = raw
        .iter()
        .filter(|c| !c.is_punctuation)
        .map(|c| c.prob)
        .fold(0.0_f32, f32::max);
    let word_threshold = min_prob.min(best_word_prob * relative_ratio).max(0.0);
    let mark_cap = max_marks_per_page.min(page_size / 2);

    let mut out = Vec::with_capacity(page_size);
    let mut marks = 0usize;
    for item in raw {
        if out.len() >= page_size {
            break;
        }
        if item.is_punctuation {
            if marks >= mark_cap || item.prob < min_prob {
                continue;
            }
            marks += 1;
        } else if item.prob < word_threshold {
            continue;
        }
        out.push(item);
    }
    out
}

/// 将中文全角标点映射为对应半角标点（无对应者返回 `None`）。
pub fn to_half_width_mark(full: &str) -> Option<&'static str> {
    Some(match full {
        "，" => ",",
        "。" => ".",
        "？" => "?",
        "！" => "!",
        "：" => ":",
        "；" => ";",
        "（" => "(",
        "）" => ")",
        "“" | "”" => "\"",
        "‘" | "’" => "'",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_punctuation_and_applies_dynamic_relative_threshold() {
        let raw = vec![
            NextWordCandidate {
                text: "，".into(),
                prob: 0.20,
                is_punctuation: true,
            },
            NextWordCandidate {
                text: "。".into(),
                prob: 0.15,
                is_punctuation: true,
            },
            NextWordCandidate {
                text: "在".into(),
                prob: 0.015,
                is_punctuation: false,
            },
            NextWordCandidate {
                text: "看".into(),
                prob: 0.0009,
                is_punctuation: false,
            },
            NextWordCandidate {
                text: "极低".into(),
                prob: 0.0001,
                is_punctuation: false,
            },
        ];
        // best_word = 0.015 -> relative = 0.00075 < min_prob(0.001) => keeps "看" (0.0009), drops "极低"
        let page = filter_next_words(raw, 5, 0.001, 0.05, 1);
        let texts: Vec<&str> = page.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, vec!["，", "在", "看"]);
        assert_eq!(to_half_width_mark("？"), Some("?"));
        assert_eq!(to_half_width_mark("、"), None);
    }
}

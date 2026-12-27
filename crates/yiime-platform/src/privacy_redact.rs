//! 本机隐私脱敏网关（`WBQ.3`）：零正则依赖、线性时间扫描。
//! 向云端翻译 / AI 联想 / 润色发请求前，在本机识别并占位遮盖代码块、Bearer Token、
//! API Key、URL 与本地文件路径，确保原始凭据与敏感路径永不出网。

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionResult {
    pub sanitized: String,
    pub placeholders: Vec<(String, String)>,
}

impl RedactionResult {
    pub fn has_redactions(&self) -> bool {
        !self.placeholders.is_empty()
    }

    pub fn restore(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for (token, original) in &self.placeholders {
            out = out.replace(token, original);
        }
        out
    }
}

fn is_delim(c: char) -> bool {
    c.is_whitespace() || matches!(c, '<' | '>' | '\'' | '"' | '(' | ')' | '[' | ']' | ',')
}

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')
}

fn scan_until_delim(s: &str, start: usize) -> usize {
    let mut end = start;
    for (off, ch) in s[start..].char_indices() {
        if is_delim(ch) {
            break;
        }
        end = start + off + ch.len_utf8();
    }
    end
}

fn match_secret_at(s: &str, i: usize) -> Option<usize> {
    let rest = &s[i..];
    let bytes = rest.as_bytes();
    if bytes.len() > 7 && rest.is_char_boundary(7) && rest[..7].eq_ignore_ascii_case("bearer ") {
        let mut k = 7;
        while k < bytes.len() && bytes[k] == b' ' {
            k += 1;
        }
        let tok_start = k;
        while k < bytes.len() && is_token_char(bytes[k]) {
            k += 1;
        }
        if k - tok_start >= 16 {
            return Some(i + k);
        }
    }
    for prefix in [
        "sk-", "pk-", "ghp-", "gho-", "glpat-", "xoxb-", "xoxp-", "xoxa-",
    ] {
        if bytes.len() >= prefix.len() + 12
            && rest.is_char_boundary(prefix.len())
            && rest[..prefix.len()].eq_ignore_ascii_case(prefix)
        {
            let mut k = prefix.len();
            while k < bytes.len() && is_token_char(bytes[k]) {
                k += 1;
            }
            if k - prefix.len() >= 12 {
                return Some(i + k);
            }
        }
    }
    for key in ["api_key", "api-key", "apikey"] {
        if bytes.len() > key.len() + 13
            && rest.is_char_boundary(key.len())
            && rest[..key.len()].eq_ignore_ascii_case(key)
        {
            let mut k = key.len();
            while k < bytes.len() && bytes[k] == b' ' {
                k += 1;
            }
            if k < bytes.len() && matches!(bytes[k], b'=' | b':') {
                k += 1;
                while k < bytes.len() && matches!(bytes[k], b' ' | b'\'' | b'"') {
                    k += 1;
                }
                let tok_start = k;
                while k < bytes.len() && is_token_char(bytes[k]) {
                    k += 1;
                }
                if k - tok_start >= 12 {
                    return Some(i + k);
                }
            }
        }
    }
    None
}

fn match_path_at(s: &str, i: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.len() - i >= 4
        && bytes[i].is_ascii_alphabetic()
        && bytes[i + 1] == b':'
        && bytes[i + 2] == b'\\'
        && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
    {
        let end = scan_until_delim(s, i + 3);
        if end > i + 3 {
            return Some(end);
        }
    }
    for prefix in ["/Users/", "/home/", "/etc/", "/var/", "/opt/", "/root/"] {
        if s[i..].starts_with(prefix)
            && (i == 0 || is_delim(s[..i].chars().next_back().unwrap_or(' ')))
        {
            let end = scan_until_delim(s, i + prefix.len());
            if end > i + prefix.len() {
                return Some(end);
            }
        }
    }
    None
}

/// 在本机将敏感片段替换为可逆占位符（`[YII_SECRET_1]` 等）。
pub fn redact_for_cloud(input: &str) -> RedactionResult {
    let mut sanitized = String::with_capacity(input.len());
    let mut placeholders = Vec::new();
    let mut counter = 1usize;
    let mut i = 0usize;

    while i < input.len() {
        let rest = &input[i..];
        let hit: Option<(&'static str, usize)> = if let Some(tail) = rest.strip_prefix("```") {
            tail.find("```").map(|off| ("CODE", i + 3 + off + 3))
        } else if let Some(end) = match_secret_at(input, i) {
            Some(("SECRET", end))
        } else if rest.starts_with("https://") || rest.starts_with("http://") {
            let scheme_len = if rest.starts_with("https://") { 8 } else { 7 };
            let end = scan_until_delim(input, i + scheme_len);
            (end > i + scheme_len).then_some(("URL", end))
        } else if let Some(end) = match_path_at(input, i) {
            Some(("PATH", end))
        } else {
            None
        };

        if let Some((label, end)) = hit {
            let token = format!("[YII_{label}_{counter}]");
            counter += 1;
            placeholders.push((token.clone(), input[i..end].to_owned()));
            sanitized.push_str(&token);
            i = end;
        } else {
            let ch = rest.chars().next().expect("non-empty slice");
            sanitized.push(ch);
            i += ch.len_utf8();
        }
    }

    RedactionResult {
        sanitized,
        placeholders,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_secrets_urls_paths_and_code_blocks_and_restores() {
        let raw = "看下 https://example.com/a?b=1 和 C:\\Users\\Alice\\secret.txt \
                   以及 /home/bob/.ssh/id_rsa 与 Authorization: Bearer abcdefghijklmnopqrstuvwx \
                   与 sk-1234567890abcdef 与 api_key=mysecretvalue1234 \
                   还有 ```rust\nlet x = 1;\n```";
        let res = redact_for_cloud(raw);
        assert!(res.has_redactions());
        assert!(!res.sanitized.contains("https://example.com"));
        assert!(!res.sanitized.contains("C:\\Users\\Alice\\secret.txt"));
        assert!(!res.sanitized.contains("/home/bob/.ssh/id_rsa"));
        assert!(!res.sanitized.contains("abcdefghijklmnopqrstuvwx"));
        assert!(!res.sanitized.contains("sk-1234567890abcdef"));
        assert!(!res.sanitized.contains("mysecretvalue1234"));
        assert!(!res.sanitized.contains("let x = 1;"));
        assert_eq!(res.restore(&res.sanitized), raw);
    }

    #[test]
    fn plain_chinese_text_passes_through_untouched() {
        let raw = "今天下午三点开会讨论输入法方案。";
        let res = redact_for_cloud(raw);
        assert!(!res.has_redactions());
        assert_eq!(res.sanitized, raw);
    }
}

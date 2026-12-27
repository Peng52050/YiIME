//! 轻量 `MCP (stdio)` 本地 Agent 造词/词库管理校验契约（`WBQ.4`）。
//!
//! 严格拦截密码态请求与非法词条格式，供可选 CLI / MCP 子命令安全导入领域术语。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpWordEntry {
    pub text: String,
    pub code: String,
    #[serde(default)]
    pub weight: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpImportRequest {
    pub scheme_id: String,
    #[serde(default)]
    pub private_context: bool,
    pub entries: Vec<McpWordEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpImportReport {
    pub accepted: Vec<McpWordEntry>,
    pub rejected_count: usize,
}

/// 校验 MCP 批量造词请求：密码/私密态一律拒绝，过滤空词/含控制符/超长词条。
pub fn validate_mcp_import(req: &McpImportRequest) -> Result<McpImportReport, String> {
    if req.private_context {
        return Err("refusing MCP word import in private/password context".to_owned());
    }
    let scheme = req.scheme_id.trim();
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        return Err(format!("invalid scheme_id: '{}'", req.scheme_id));
    }
    if req.entries.len() > 2_000 {
        return Err("batch too large: max 2000 entries per MCP import".to_owned());
    }
    let mut accepted = Vec::with_capacity(req.entries.len());
    let mut rejected_count = 0usize;
    for entry in &req.entries {
        let text = entry.text.trim();
        let code = entry.code.trim();
        let valid_text =
            !text.is_empty() && text.chars().count() <= 32 && !text.chars().any(char::is_control);
        let valid_code = !code.is_empty()
            && code.len() <= 64
            && code
                .chars()
                .all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\\'));
        if valid_text && valid_code {
            accepted.push(McpWordEntry {
                text: text.to_owned(),
                code: code.to_owned(),
                weight: entry.weight,
            });
        } else {
            rejected_count += 1;
        }
    }
    Ok(McpImportReport {
        accepted,
        rejected_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_private_context_and_filters_malformed_entries() {
        let priv_req = McpImportRequest {
            scheme_id: "pinyin".into(),
            private_context: true,
            entries: vec![McpWordEntry {
                text: "测试".into(),
                code: "ceshi".into(),
                weight: 100,
            }],
        };
        assert!(validate_mcp_import(&priv_req).is_err());

        let req = McpImportRequest {
            scheme_id: "pinyin".into(),
            private_context: false,
            entries: vec![
                McpWordEntry {
                    text: "逸输入法".into(),
                    code: "yishurufa".into(),
                    weight: 500,
                },
                McpWordEntry {
                    text: "bad\nline".into(),
                    code: "bad".into(),
                    weight: 0,
                },
                McpWordEntry {
                    text: "空码".into(),
                    code: "  ".into(),
                    weight: 0,
                },
            ],
        };
        let report = validate_mcp_import(&req).unwrap();
        assert_eq!(report.accepted.len(), 1);
        assert_eq!(report.rejected_count, 2);
    }
}

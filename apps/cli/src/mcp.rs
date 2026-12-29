//! `WBW.8`：可选轻量 `MCP (stdio)` JSON-RPC 服务（默认关闭，需显式开启 `[wave_bw] mcp_enabled = true`）。
//!
//! 复刻 `yiime_platform::mcp_words::validate_mcp_import` 安全边界，严禁密码/私密态写入。

use std::io::{BufRead, Write};

use serde_json::{Value, json};
use yiime_platform::mcp_words::{McpImportRequest, validate_mcp_import};

/// 处理单条 JSON-RPC 2.0 请求并返回响应（通知消息返回 `None`）。
pub fn handle_jsonrpc_line(line: &str, mcp_enabled: bool) -> Option<Value> {
    let req: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(err) => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("parse error: {err}") }
            }));
        }
    };
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "yiime-mcp", "version": env!("CARGO_PKG_VERSION") }
        })),
        "tools/list" => Ok(json!({
            "tools": [{
                "name": "validate_words",
                "description": "Validate batch user word entries (refuses private/password contexts)",
                "inputSchema": { "type": "object" }
            }]
        })),
        "tools/call" => {
            if !mcp_enabled {
                Err((
                    -32001,
                    "MCP server is disabled in config ([wave_bw] mcp_enabled = false)".to_owned(),
                ))
            } else {
                let tool_name = req
                    .get("params")
                    .and_then(|p| p.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if tool_name != "validate_words" {
                    return id.map(|id| {
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "error": { "code": -32601, "message": format!("unknown tool: {tool_name}") }
                        })
                    });
                }
                let args = req
                    .get("params")
                    .and_then(|p| p.get("arguments"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let parsed: McpImportRequest = match serde_json::from_value(args) {
                    Ok(v) => v,
                    Err(e) => return id.map(|id| {
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "error": { "code": -32602, "message": format!("invalid params: {e}") }
                        })
                    }),
                };
                match validate_mcp_import(&parsed) {
                    Ok(report) => Ok(json!({
                        "content": [{ "type": "text", "text": serde_json::to_string(&report).unwrap_or_default() }]
                    })),
                    Err(msg) => Err((-32002, msg)),
                }
            }
        }
        _ => Err((-32601, format!("method not found: {method}"))),
    };
    let id = id?;
    Some(match result {
        Ok(value) => json!({ "jsonrpc": "2.0", "id": id, "result": value }),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message }
        }),
    })
}

/// 在 stdio 上运行 MCP JSON-RPC 循环（仅当 `mcp_enabled` 为 `true` 时允许写入/校验）。
pub fn run_stdio(mcp_enabled: bool) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(resp) = handle_jsonrpc_line(&line, mcp_enabled) {
            writeln!(stdout, "{resp}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_refuses_when_disabled_and_rejects_private_context() {
        let call = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "validate_words",
                "arguments": {
                    "scheme_id": "pinyin",
                    "private_context": false,
                    "entries": [{ "text": "测试", "code": "ceshi", "weight": 10 }]
                }
            }
        })
        .to_string();
        let disabled = handle_jsonrpc_line(&call, false).unwrap();
        assert_eq!(disabled["error"]["code"], -32001);

        let enabled = handle_jsonrpc_line(&call, true).unwrap();
        assert!(enabled.get("result").is_some());

        let priv_call = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "validate_words",
                "arguments": {
                    "scheme_id": "pinyin",
                    "private_context": true,
                    "entries": [{ "text": "秘密", "code": "mimi", "weight": 1 }]
                }
            }
        })
        .to_string();
        let rejected = handle_jsonrpc_line(&priv_call, true).unwrap();
        assert_eq!(rejected["error"]["code"], -32002);
    }
}

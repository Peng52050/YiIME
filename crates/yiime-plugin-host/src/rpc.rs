//! JSON-RPC 2.0 子进程 `stdin/stdout` 传输层（净室实现，零重依赖）。
//!
//! 严格执行：单行响应 `<= MAX_RPC_LINE_BYTES`（1 MiB）、嵌套深度 `<= MAX_JSON_DEPTH`（64 层）、
//! 空闲超时自动回收子进程、独立 `data_dir` 作为工作目录避免污染插件包目录。

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    IDLE_RECLAIM_TIMEOUT, MAX_RPC_LINE_BYTES, PluginError, PluginManifest, validate_rpc_line,
};

/// JSON-RPC 2.0 请求帧。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcRequest {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

impl RpcRequest {
    pub fn new(id: u64, method: impl Into<String>, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            id,
            method: method.into(),
            params,
        }
    }

    pub fn encode_line(&self) -> Result<Vec<u8>, PluginError> {
        let mut line =
            serde_json::to_vec(self).map_err(|e| PluginError::InvalidManifest(e.to_string()))?;
        validate_rpc_line(&line)?;
        line.push(b'\n');
        Ok(line)
    }
}

/// JSON-RPC 2.0 响应帧。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcResponse {
    pub jsonrpc: String,
    pub id: u64,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<Value>,
}

impl RpcResponse {
    pub fn decode_line(line: &[u8]) -> Result<Self, PluginError> {
        let trimmed = line.strip_suffix(b"\n").unwrap_or(line);
        let trimmed = trimmed.strip_suffix(b"\r").unwrap_or(trimmed);
        validate_rpc_line(trimmed)?;
        let resp: Self = serde_json::from_slice(trimmed)
            .map_err(|e| PluginError::InvalidManifest(e.to_string()))?;
        if resp.jsonrpc != "2.0" {
            return Err(PluginError::InvalidManifest(
                "jsonrpc version must be 2.0".into(),
            ));
        }
        Ok(resp)
    }
}

/// 从任意 `BufRead` 中受限读取单行（防无换行超长输出打爆内存）。
pub fn read_bounded_line(
    reader: &mut impl BufRead,
    out: &mut Vec<u8>,
) -> Result<usize, PluginError> {
    out.clear();
    let mut total = 0usize;
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Ok(total);
        }
        let newline_pos = chunk.iter().position(|&b| b == b'\n');
        let take = newline_pos.map_or(chunk.len(), |i| i + 1);
        total = total.saturating_add(take);
        if total > MAX_RPC_LINE_BYTES {
            reader.consume(take);
            return Err(PluginError::LineTooLarge);
        }
        out.extend_from_slice(&chunk[..take]);
        reader.consume(take);
        if newline_pos.is_some() {
            return Ok(total);
        }
    }
}

const RPC_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// 多进程插件 `stdin/stdout` 会话（析构、超时或空闲超阈值时自动终止子进程）。
pub struct StdioPluginClient {
    child: Child,
    stdin: ChildStdin,
    rx: std::sync::mpsc::Receiver<Result<Vec<u8>, PluginError>>,
    next_id: u64,
    last_used: Instant,
}

impl StdioPluginClient {
    /// 启动经过校验与授权的插件子进程，将工作目录隔离至 `data_dir`。
    pub fn spawn(manifest: &PluginManifest, data_dir: &Path) -> Result<Self, PluginError> {
        manifest.validate()?;
        std::fs::create_dir_all(data_dir)?;
        let mut cmd = Command::new(&manifest.command[0]);
        cmd.args(&manifest.command[1..])
            .current_dir(data_dir)
            .envs(&manifest.env)
            .env("YIMA_PLUGIN_DATA_DIR", data_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| PluginError::InvalidManifest("missing child stdin".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| PluginError::InvalidManifest("missing child stdout".into()))?;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let _ = std::thread::Builder::new()
            .name("yiime-plugin-rpc-reader".to_owned())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    let mut buf = Vec::with_capacity(256);
                    match read_bounded_line(&mut reader, &mut buf) {
                        Ok(0) => break,
                        Ok(_) => {
                            if tx.send(Ok(buf)).is_err() {
                                break;
                            }
                        }
                        Err(err) => {
                            let _ = tx.send(Err(err));
                            break;
                        }
                    }
                }
            });
        Ok(Self {
            child,
            stdin,
            rx,
            next_id: 1,
            last_used: Instant::now(),
        })
    }

    /// 发送一条 JSON-RPC 2.0 请求并在受限超时内读取单行响应（`P1-8` 超时熔断并终止挂死子进程）。
    pub fn call(&mut self, method: &str, params: Value) -> Result<RpcResponse, PluginError> {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let req = RpcRequest::new(id, method, params);
        let payload = req.encode_line()?;
        self.stdin.write_all(&payload)?;
        self.stdin.flush()?;
        let buf = match self.rx.recv_timeout(RPC_READ_TIMEOUT) {
            Ok(Ok(line)) if !line.is_empty() => line,
            Ok(Ok(_)) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(PluginError::InvalidManifest("plugin closed stdout".into()));
            }
            Ok(Err(err)) => return Err(err),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                let _ = self.child.kill();
                return Err(PluginError::InvalidManifest("plugin rpc timed out".into()));
            }
        };
        self.last_used = Instant::now();
        let resp = RpcResponse::decode_line(&buf)?;
        if resp.id != id {
            return Err(PluginError::InvalidManifest(
                "json-rpc response id mismatch".into(),
            ));
        }
        Ok(resp)
    }

    /// 是否达到 10 分钟空闲自动回收阈值。
    pub fn is_idle_expired(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last_used) >= IDLE_RECLAIM_TIMEOUT
    }
}

impl Drop for StdioPluginClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn encodes_and_decodes_json_rpc_lines_with_bounds() {
        let req = RpcRequest::new(42, "rank", serde_json::json!({ "candidates": ["你好"] }));
        let line = req.encode_line().unwrap();
        assert!(line.ends_with(b"\n"));

        let mut reader =
            Cursor::new(br#"{"jsonrpc":"2.0","id":42,"result":{"scores":[1.0]}}"#.to_vec());
        let mut buf = Vec::new();
        let n = read_bounded_line(&mut reader, &mut buf).unwrap();
        assert!(n > 0);
        let resp = RpcResponse::decode_line(&buf).unwrap();
        assert_eq!(resp.id, 42);
        assert!(resp.result.is_some());

        let mut huge = Cursor::new(vec![b'a'; MAX_RPC_LINE_BYTES + 16]);
        assert!(matches!(
            read_bounded_line(&mut huge, &mut buf),
            Err(PluginError::LineTooLarge)
        ));
    }
}

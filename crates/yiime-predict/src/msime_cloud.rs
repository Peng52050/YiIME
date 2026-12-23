//! 水杉输入法（Metasequoia IME）专用云服务协议适配层（`WAO.3`）。
//!
//! 定义 `/v1/cloud/candidates` 与 `/v1/translate` 的类型化请求/响应与端点拼接规则，
//! 与通用 OpenAI 兼容聊天联想通道保持解耦。

use serde::{Deserialize, Serialize};

pub const CLOUD_CANDIDATES_PATH: &str = "/v1/cloud/candidates";
pub const TRANSLATE_PATH: &str = "/v1/translate";

/// 云端候选请求载荷。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudCandidatesRequest {
    pub input: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub context: String,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    5
}

/// 云端候选响应载荷。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudCandidatesResponse {
    #[serde(default)]
    pub candidates: Vec<String>,
}

/// 翻译请求载荷。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslateRequest {
    pub text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    pub target: String,
}

/// 翻译响应载荷。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslateResponse {
    pub translated: String,
}

/// 规范化基础地址并拼接子端点，避免重复斜杠。
pub fn endpoint_url(base_url: &str, path: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    let suffix = path.trim_start_matches('/');
    format!("{base}/{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_urls_and_roundtrips_msime_cloud_payloads() {
        assert_eq!(
            endpoint_url("https://api.msime.app/", CLOUD_CANDIDATES_PATH),
            "https://api.msime.app/v1/cloud/candidates"
        );
        assert_eq!(
            endpoint_url("https://api.msime.app", TRANSLATE_PATH),
            "https://api.msime.app/v1/translate"
        );

        let req = CloudCandidatesRequest {
            input: "nihao".to_owned(),
            context: "大家".to_owned(),
            limit: 3,
        };
        let json = serde_json::to_string(&req).unwrap();
        let decoded: CloudCandidatesRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, req);

        let resp: CloudCandidatesResponse =
            serde_json::from_str(r#"{"candidates":["你好","拟好"]}"#).unwrap();
        assert_eq!(resp.candidates, vec!["你好", "拟好"]);

        let tr_req = TranslateRequest {
            text: "你好".to_owned(),
            source: "zh".to_owned(),
            target: "en".to_owned(),
        };
        let tr_json = serde_json::to_string(&tr_req).unwrap();
        assert!(tr_json.contains("\"target\":\"en\""));
        let tr_resp: TranslateResponse = serde_json::from_str(r#"{"translated":"hello"}"#).unwrap();
        assert_eq!(tr_resp.translated, "hello");
    }
}

# 跨端同步、零 OpenSSL 目录校验与移动端端侧演进设计（`WBO.8`）

本文档定义 Windows ↔ macOS ↔ Android 之间的 `user/` 同步协议、零 OpenSSL 单源目录校验器，以及 Android 端侧轻量化模型与 `WT.4` 远端语言包契约。全部实现遵循净室原则，不包含任何 `GPL-3.0` 或 `CC BY-NC-SA 4.0` 代码、权重或语料。

## 1. 跨端 `user/` 同步包与双通道传输

- **实现位置**：`crates/yiime-clipboard-sync/src/user_sync.rs`
- **同步范围**（`SyncCategory`）：
  - `vocab_freq`：个人词频与学习增量记录
  - `custom_scheme`：自定义方案配置与码表增量
  - `theme_overrides`：主题稀疏差分覆写
- **双通道描述符**（`SyncTransportDescriptor`）：
  - `lan_p2p`：局域网端到端直传（承载在现有 `SPAKE2` + `Noise XX` 的 `SecureChannel` 之上）；清单仅记录 `pair_secret` 的 `SHA-256` 指纹（`pair_secret_sha256`），**绝不**序列化明文配对口令。
  - `web_dav_fallback`：离网或对端不可达时的标准 WebDAV 快照兜底（仅记录 `endpoint_url` 与 `namespace`，凭据留在系统钥匙串/环境变量）。
- **安全与边界约束**：
  - `validate_relative_path` 严格拒绝绝对路径、盘符（`:`）、反斜杠（`\`）、NUL 字节、空段与 `.`/`..` 穿越。
  - 单条目上限 `16 MiB`（`MAX_SYNC_ENTRY_BYTES`），单包上限 `2048` 条（`MAX_SYNC_ENTRIES`）。
  - 解包 `SyncBundle::from_json_bytes` 校验格式版本、重复条目、孤儿载荷、字节长度与小写十六进制 `SHA-256`。
- **冲突安全合并**（`plan_merge`）：
  - 相同摘要与删除态返回 `SkipIdentical`。
  - 对 `custom_scheme` 与 `theme_overrides` 在 `conflict_window_ms` 窗口内的双向修改返回 `KeepBothConflict`，另存 `.conflict-<device_id>` 副本，避免静默覆盖用户手写配置。
  - 其余条目按 LWW 决胜；同毫秒删除墓碑优先，再按 `device_id` 字典序稳定破平。

## 2. 零 OpenSSL 纯 Rust 目录校验（对齐 `WBN.2`）

- **实现位置**：`crates/yiime-core/src/catalog_verify.rs`
- **设计目标**：Android 与轻量宿主无需引入 `native-tls` / OpenSSL，即可复用同一套 `sha2`（`0.11`）校验逻辑验证 `assets/catalog/` 派生目录条目与下载文件。
- **校验顺序**：
  1. `supports_platform`：平台白名单过滤（空列表视为全平台通用）。
  2. `size_bytes`：当条目声明非零字节数时校验精确长度（兼容 JSON `sizeBytes` 别名）。
  3. `normalize_sha256_hex` + `digests_equal`：校验 64 位十六进制格式并常量时间比对小写 `SHA-256`。
- **大文件保护**：`verify_file` 使用固定 `64 KiB` 缓冲区流式哈希，避免大词库校验峰值内存抖动。

## 3. Android 端侧 INT8 / NNAPI 画像与 `WT.4` 语言包契约

- **实现位置**：`crates/yiime-neural/src/mobile_profile.rs`
- **端侧预算画像**（`android_lightweight_profile`）：
  - 默认 `int8` 量化，内存预算上限 `64 MiB`，不强制依赖 `ONNX Runtime`。
  - `select_accelerator` 优先序：`NNAPI`（仅在开关开启且 Android API >= `27`）→ `CPU INT8 DotProd` → `CPU NEON`。
- **`WT.4` 远端语言包清单**（`RemoteLanguagePackManifest`）：
  - 覆盖 `zh-Hant`（繁体）、`yue`（粤语）与 `zhuyin`（注音）。
  - 可直接通过 `as_catalog_entry()` 复用 `yiime_core::catalog_verify`。
  - `validate()` 强制要求非空 `size_bytes`、合法 64 位 `sha256`、目标平台匹配，并拦截 `GPL-3.0` 与 `CC BY-NC-SA` 许可证标记。

## 4. 净室红线

- 禁止将 `ximeiorg/Xime`（`GPL-3.0`）、`XimeYao`、`predictive-text`（`CC BY-NC-SA 4.0`）或 `xime-index`（`CC BY-NC-SA 4.0`）的代码、权重、语料或索引数据引入上述模块。
- 端侧模型训练与语言包数据均须使用知意自研或商业兼容许可来源。

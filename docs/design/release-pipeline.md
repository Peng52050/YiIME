# 发版流水线

发版就是把某一版装到用户机器上的那条路：编译、打包、签名索引、公开下载。仓库里三条流水线各管一段。

## 三条流水线

| 流水线 | 触发 | 干什么 |
| :--- | :--- | :--- |
| `portable.yml` | push main / 手动 | Windows runner 编译并打两档便携包（UNSIGNED-QA 变体），产物作为 Actions artifact；也用来验收「这版能打出来」 |
| `release.yml` | 推 `v<版本>` 标签 | 建草稿 Release → 各平台打包 → 合并摘要 → 生成并签发索引 → 转正 → 更新主线的 `assets/catalog` → 触发官网构建 |
| `release-publish.yml` | 手动 | 只做发版的后半段：把 `portable.yml` 的远端产物传上草稿、转正、签索引、同步目录。Windows 单独发版、或代码签名证书没配时走这条 |

## Windows 单独发版的实际步骤

1. 改代码 → 提交 → 推分支 → 开 PR → 合并到 main，**CI 必须绿**。
2. 在 main 上手动触发 `portable.yml`，拿到两档便携包的产物（artifact 名带版本与提交）。
3. 把两档的精确字节数与 SHA-256 写进 `CHANGELOG.md` 的本版条目（与最终发布的那个构建一致）。
4. 推 `v<版本>` 标签。标签指向的提交必须在 main 上，且版本号与 tag 一致、不带 `-dev`。
5. 手动触发 `release-publish.yml`，填：标签（如 `v1.2.3`）+ `portable.yml` 那次**运行 ID**。
6. 流水线依次做完：补草稿标签 → 传远端产物 → 合并摘要与构建信息 → 转正草稿 → 生成并签发索引 → 验签 → 更新主线的 `assets/catalog/releases.json` 与 `.sig` → 触发官网构建。
7. 验收：Release 附件齐全、索引里该版本的下载地址是 `/releases/download/v<版本>/`、`SHA256SUMS` 与 `CHANGELOG.md` 一致。

## 前提与门禁

- 仓库 secret `YIMA_INDEX_SIGNING_KEY`：版本索引的 ed25519 私钥。**必需**，软件内检查更新只认签过名的索引，缺了这条流水线会直接失败。
- 仓库 secret `YIIME_WINDOWS_PFX_BASE64` / `YIIME_WINDOWS_PFX_PASSWORD`：Windows 代码签名证书。配了才有「四个二进制 Authenticode 有效」的正式包；没配就只能发未签名的变体（`package-portable.py` 的正式模式会逐一校验签名，走不通）。
- 仓库 secret `YIMA_ANDROID_KEYSTORE*`：发 Android APK 时必需；不发 Android 就用不到。
- `YIMA_WEB_TOKEN`：可选，有就让官网重新构建下载页。

## 踩过的坑

- `gh release create --draft` 建出来的是**没挂标签的草稿**（`tag_name` 是 `untagged-*`），按标签上传会报 `release not found`；先把标签补上再传。
- 草稿里资产的 `browser_download_url` 是 `untagged-*`；`releases_json.py` 现在按标签拼正式地址，索引在草稿态就能生成，转正前后内容一致，合并目录也不会再对不上。
- `release-publish.yml` 的 `artifact_run` 填**运行 ID**（Actions 页面 URL 里那串数字），不是运行编号：填编号会被 `gh run download` 当成运行 ID 去查，直接 404。
- `releases_json.py --draft-tag` 只认仍是草稿的发布；已经转正的发布要按正式发布收，否则报「expected exactly one draft release」。
- CI 里必须覆盖 `CARGO_TARGET_DIR`：仓库 `.cargo/config.toml` 的 target-dir 是本机 Windows 绝对路径，Linux 上会算出 `/.../D:/ProgramData/...` 这种非法路径。
- `update_catalog.py` 明确拒绝把文件名带 `UNSIGNED` 的包写进正式更新索引（QA 文件不能进正式目录）。
- 正式包模式要求 `Get-AuthenticodeSignature` 全部 Valid；没有证书时别指望它跑通。

## 只在 Windows 上开发，能不能简化发布流水线

能，但要分清两件事：**发版流水线**能简化，**CI** 不该跟着砍。

发版这边确实冗余：`release.yml` 的 macOS / linux-packages / linux-appimage / android 四个作业各自要证书、密钥库、容器与 Fcitx5 版本矩阵，而产品只在 Windows 上发。去掉它们之后，`v<版本>` 标签直接对应「一个 Windows 正式包 + 一份签过的索引」，不用再靠「建草稿 → 取消流水线 → 手工传包」这套绕法（1.0.0–1.2.2 就是这么发的）。

简化后要接受两件事：

- **代码签名证书仍然是硬门槛**。简化的是平台数量，不是签名。正式包模式要求四个二进制的 Authenticode 有效；没有证书就只能说「发的是未签名变体」，索引与包名要按 QA 变体的约定走（文件名不能带 `UNSIGNED` 才能进正式目录）。
- **非 Windows 平台的回归会晚些才暴露**。core crate 是跨平台共享的，macOS 的 `Tone::Marker` 残留、Linux 的安装脚本路径这类问题，都是靠 macOS / Linux 的 CI 作业先发现的。开发集中在 Windows 不等于这些作业没有价值；它们是发布前的哨兵，不是发布流程本身。

具体取舍建议：保留 `release.yml` 里的 Windows 作业与 `publish` 作业，去掉另外三个平台的作业（要留 Android / Linux 包时再加回来），CI 侧保留 Linux 的 core 作业（跨平台编译与测试最便宜），macOS 与 Android 作业按发版频率决定是否常驻。

## 给 AI 的指令

下次要发版，把下面这段连同版本号一起发给它，它会按上面的步骤做到底：

```text
给 YiIME 发 v<版本> 正式版，按仓库的发布流程来（见 docs/design/release-pipeline.md）：

1. 先确认 main 是绿的（ci.yml 七个 job 全 success），工作区干净。
2. 在 main 上手动触发 portable.yml，拿到两档便携包的产物；把两档的字节数与 SHA-256 写进 CHANGELOG.md 的本版条目，提交并推 main。
3. 推 v<版本> 标签（标签必须落在 main 上）。
4. 触发 release-publish.yml，填标签与 portable 那次运行编号，让流水线传产物、签索引、转正 Release、同步主线的 assets/catalog。
5. 跑完把 Release 链接、两档包的字节数与 SHA-256、索引条目核对结果报给我；流水线红了就把失败步骤与日志贴出来，别自己猜。
6. 过程文件一律放 D:\ProgramData\.Temp，不要留在仓库里；仓库里只留必要的开发文档。
```

索引与检查更新的设计见 [更新检查](update.md)；发布流程在 `.github/workflows/release.yml` 头部注释里也有摘要。

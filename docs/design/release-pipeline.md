# 发版流水线

发版就是把某一版装到用户机器上的那条路：编译、打包、签名索引、公开下载。这篇写**流程**与**踩过的坑**，
按这里的顺序做就不会重复栽。

## 三条流水线各管一段

| 流水线 | 触发 | 干什么 |
| :--- | :--- | :--- |
| `portable.yml` | push main / 手动 | Windows runner 编译并打两档便携包，产物作为 artifact。手动触发时用 `profile` 选档案：`qa`（测试验收包）或 `release`（正式未签名便携包，供 release-publish 转正） |
| `macos-qa.yml` | 手动 | `macos-26` 无凭据构建 ad-hoc 签名的 Universal / 单架构 `.pkg`（默认 `--lite`），产出 `commit.txt`、`QA-ONLY.txt` 与 `SHA256SUMS`，绝不标 `latest` |
| `android-qa.yml` | 手动 | Ubuntu runner（NDK `29.0.13599879` + platform 36）无凭据构建 `arm64-v8a` / `x86_64` debug 或未签名 QA release APK，产出 `commit.txt`、`QA-ONLY.txt` 与 `SHA256SUMS` |
| `macos-release.yml` | 手动 | `macos-26` 使用 Developer ID Application/Installer 与 `notarytool` 签名公证并钉票据，缺 Secrets 时立即优雅失败；产出 `SHA256SUMS-macos` 与 `build-info-macos.json` |
| `android-release.yml` | 手动 | Ubuntu runner 解码 `KEYSTORE_BASE64` 执行多 ABI `assembleRelease`（可选 `bundleRelease` AAB）并用 `apksigner verify` 验签；缺 Secrets 时立即优雅失败 |
| `release.yml` | 推 `v<版本>` 标签 | 建草稿 Release → Windows 打包（安装包 + 代码签名）→ 合并摘要 → 转正 → 生成并签发索引 → 更新主线的 `assets/catalog` → 触发官网构建 |
| `release-publish.yml` | 手动 | 拉取 Windows `artifact_run`（及可选 `macos_run` / `android_run`），校验 `commit.txt` 并拒绝 `QA-ONLY.txt`，合并多端 `SHA256SUMS-*` 与 `build-info-*.json`，签索引、转正草稿并同步目录 |

### macOS / Android 正式发布 Secrets（`WBO.3` / `WBO.4`）

| 平台 | 仓库 Secret | 用途 |
| :--- | :--- | :--- |
| macOS | `YIMA_CERT_P12` / `YIMA_CERT_PASSWORD` | Base64 编码的 Developer ID `.p12` 证书及密码（仅在临时钥匙串使用，任务结束删除） |
| macOS | `YIMA_SIGN_IDENTITY` / `YIMA_INSTALLER_IDENTITY` | `Developer ID Application` 与 `Developer ID Installer` 签名标识 |
| macOS | `YIMA_NOTARY_KEY` / `YIMA_NOTARY_KEY_ID` / `YIMA_NOTARY_ISSUER` | App Store Connect API `.p8`（Base64）、Key ID 与 Issuer ID，用于 `notarytool` 公证与 `stapler staple` |
| Android | `KEYSTORE_BASE64` / `KEYSTORE_PASSWORD` / `KEY_ALIAS` / `KEY_PASSWORD` | Release Keystore（Base64 解码后映射为 `build.gradle.kts` 所需的 `YIMA_ANDROID_KEYSTORE*` 环境变量） |

## Windows 单平台正式发版（当前实际在用的流程）

1. **main 必须绿**：`ci.yml` 七个 job 全 success。
2. 写 `CHANGELOG.md` 的本版条目（亮点、修、已知问题），**先不写便携包校验值**——见坑 7。
3. 提交并推 main，等 CI。
4. 推 `v<版本>` 标签：必须落在 main 上，且是 `v<数字>.<数字>.<数字>` 形式（`update_catalog.py` 只认这种）。
   `release.yml` 的 prepare 会建出草稿；它的 Windows 作业要代码签名证书与产品数据，没配齐就停在草稿，
   这一轮可以**取消**（草稿会留着给下一步用）。
5. 用**标签**作 ref 手动触发 `portable.yml`，`profile=release`：产出「正式未签名便携包」档案（见坑 4、6）。
6. 从该产物取两档包的字节数与 SHA-256，**回填** `CHANGELOG.md`（提交推 main），
   并用回填后的 `CHANGELOG.md` 重新生成发布说明、覆盖草稿正文。
7. 手动触发 `release-publish.yml`，填：标签 + 第 5 步那次 portable **运行 ID**。流水线依次做完：
   补草稿标签 → 传产物 → 合并摘要与构建信息 → 转正草稿 → 生成并签发索引 → 验签 → 更新主线的
   `assets/catalog/releases.json` 与 `.sig` → 触发官网构建。
8. 验收：Release 附件齐全、两档包摘要与 `CHANGELOG.md` 一致、更新索引里有本版且下载地址是
   `/releases/download/v<版本>/`。

## 前提与门禁

- 仓库 secret `YIMA_INDEX_SIGNING_KEY`：版本索引的 ed25519 私钥。**必需**，软件内检查更新只认签过名的索引，缺了这条流水线会直接失败；本机读不出来，只能由流水线签。
- 仓库 secret `YIIME_WINDOWS_PFX_BASE64` / `YIIME_WINDOWS_PFX_PASSWORD`：Windows 代码签名证书。
  配了才有「四个二进制 Authenticode 有效」的代码签名包；没配就走 `portable.yml` 的 `release` 档（正式未签名）。
- 仓库 secret `YIMA_ANDROID_KEYSTORE*`：发 Android APK 时必需；不发 Android 就用不到。
- `YIMA_WEB_TOKEN`：可选，有就让官网重新构建下载页。

## 三种包档案，别混

| 档案 | 产出方式 | 能不能发 |
| :--- | :--- | :--- |
| `UNSIGNED-QA` | `portable.yml` 默认档（`profile=qa`） | **不能**：包内有 `QA-ONLY.txt`、默认关闭更新检查，发布流水线与 `update_catalog.py` 都会拒绝 |
| `UNSIGNED-RELEASE` | `portable.yml` 的 `profile=release` | 能：正式但未代码签名，包内无 QA 标记、更新检查开着 |
| 代码签名包 | `release.yml` 的 Windows 作业（签完四个二进制再打包） | 能，但要 `YIIME_WINDOWS_PFX_*` |

## 踩过的坑

1. **草稿没有标签**：`gh release create --draft` 建出来的草稿 `tag_name` 是 `untagged-*`，
   按标签上传或下载都会报 `release not found`。先把标签补上（`PATCH` 草稿的 `tag_name`）。
2. **草稿资产的下载地址是 `untagged-*`**：只有转正成正式 Release 后才是 `/releases/download/v<版本>/…`。
   所以**索引必须在转正之后生成**（发布流水线正是这个顺序），否则更新索引里的下载地址对不上。
3. **`--draft-tag` 只认仍是草稿的发布**：`releases_json.py --draft-tag v1.2.8` 遇到已转正的发布会报
   「expected exactly one draft release」。已转正的发布要按正式发布收，不要再带这个参数。
4. **`portable.yml` 默认打的是 QA 档案**：不显式传 `profile=release` 就会拿到 `UNSIGNED-QA` 档案，
   发布流水线的守卫会直接拒绝。
5. **产物的提交必须与标签一致**：`release-publish.yml` 有守卫（`产物 commit 与标签不一致`）。
   所以要用**标签**作 ref 去触发 `portable.yml`，而不是 main。
6. **打包不是逐字节可复现**：同一份源码两次打包的 SHA-256 不同（压缩时间戳）。
   所以 `CHANGELOG.md` 里的便携包校验值必须按**最终发布的那一次构建**回填，且是**先发版、后回填**。
7. **CI 显式设置 `CARGO_TARGET_DIR`**：`.cargo/config.toml` 已不再硬编码 Windows 本机 `target-dir`（避免污染 Linux/macOS 构建）；
   CI 与本地 Windows 开发仍显式通过环境变量 `CARGO_TARGET_DIR`（或 gitignored `.cargo/config.local.toml`）指定隔离构建目录。
8. **`release.yml` 的 Windows 作业要代码签名证书**，没配就停在那一步；它还要拉产品数据，
   上游资产 404 时会以「缺产品数据」失败。Windows 单平台发版可以不走它，走 `portable.yml` 的 release 档。
9. **同一个草稿会被别的平台作业污染**（已处理）：`release.yml` 原来还有 macOS / Linux / Android 作业，
   都往同一个标签的草稿上传产物，会污染正式包。现在 `release.yml` 只剩 Windows 一个平台作业，
   别的平台作业已移除；要加回时记得别和别的平台共用同一份草稿。
10. **主线会被资产签名流水线推进**：`assets.yml` 会往 main 提交签过名的目录，本地推送可能撞上非快进；
    先 `git fetch` 再 `rebase origin/main`。
11. **索引私钥只存在于仓库 secret**：本机读不出来，「签索引」这一步只能由流水线做。
12. **`artifact_run` 填运行 ID**（Actions 页面 URL 里那串数字），不是运行编号：填编号会被 `gh run download`
    当成运行 ID 去查，直接 404。
13. **发布前 main 必须绿**，而且 `core` 作业里的 Fcitx5 面板 CTest 会偶发超时；
    若它成片失败，先看是不是服务端 IPC 改动引起的真回归（Linux 前端连不上服务端时表现为
    「服务端收到会话请求后断开管道」，几十个 C++ 用例一起红）。
    1.2.8 就是这么查出来的真回归：服务端把 `PROTOCOL_VERSION` 从 11 升到 12，Linux 的 C++ 前端
    （`apps/linux/fcitx5`、`apps/linux/fcitx4`）仍硬编码 11，服务端版本不一致就断连（
    `apps/linux/server/src/ipc/connection.rs`），于是 Fcitx5 面板测试成片红。
    **升 `PROTOCOL_VERSION` 一定要同步前端**：`tools/release/check-checkout-inputs.py` 现在会比对
    C++ 源码里 `"protocol", N` 与 Rust 侧常量，不一致就在 CI 里报错。

## 只在 Windows 上开发，能不能简化发布流水线

能，但要分清两件事：**发版流水线**能简化，**CI** 不该跟着砍。

发版这边确实冗余：`release.yml` 的 macOS / linux-packages / linux-appimage / android 四个作业各自要证书、密钥库、容器与 Fcitx5 版本矩阵，而产品只在 Windows 上发；而且它们都往同一个草稿上传产物，不取消就会污染正式包。去掉它们之后，`v<版本>` 标签直接对应「一个 Windows 正式包 + 一份签过的索引」，不用再靠「建草稿 → 取消流水线 → 手工传包」这套绕法（1.0.0–1.2.2 就是这么发的）。

简化后要接受两件事：

- **代码签名证书仍然是硬门槛**。简化的是平台数量，不是签名。没有证书就发「正式未签名」档（`portable.yml` 的 `profile=release` ✓），包名不带 `UNSIGNED` 才能进正式更新目录 ✓。
- **非 Windows 平台的回归会晚些才暴露**。core crate 是跨平台共享的，macOS 的 `Tone::Marker` 残留、Linux 的安装脚本路径这类问题，都是靠 macOS / Linux 的 CI 作业先发现的。开发集中在 Windows 不等于这些作业没有价值；它们是发布前的哨兵，不是发布流程本身。

具体取舍建议：**已实施**——`release.yml` 保留 Windows 作业与 `publish` 作业，macOS / linux-packages / linux-appimage / android 四个作业已删除（要留 Android / Linux 包时再加回来），标签触发只剩 `v*` 与 `windows-v*`。CI 侧保留 Linux 的 core 作业（跨平台编译与测试最便宜），macOS 与 Android 作业按发版频率决定是否常驻。

## 给 AI 的指令

下次要发版，把下面这段连同版本号一起发给它，它会按上面的步骤做到底：

```text
给 YiIME 发 v<版本> 正式版，按仓库的发布流程来（见 docs/design/release-pipeline.md）：

1. 先确认 main 是绿的（ci.yml 七个 job 全 success），工作区干净。
2. 在 main 上写 CHANGELOG 的本版条目并推 main，等 CI 绿。
3. 推 v<版本> 标签；release.yml 建出草稿后取消那一轮（Windows 作业要代码签名证书，没配齐会停在草稿；便携包由 portable.yml 出）。
4. 用标签作 ref 手动触发 portable.yml，profile=release，拿到正式发布档的两档便携包。
5. 把这两档包的实际字节数与 SHA-256 回填 CHANGELOG 并提交推 main，用回填后的 CHANGELOG 重新生成发布说明覆盖草稿正文。
6. 手动触发 release-publish.yml，填标签与第 4 步那次运行的 ID，让流水线传产物、签索引、转正 Release、同步主线的 assets/catalog。
7. 跑完把 Release 链接、两档包的字节数与 SHA-256、索引条目核对结果报给我；流水线红了就把失败步骤与日志贴出来，别自己猜。
8. 过程文件一律放 D:\ProgramData\.Temp，不要留在仓库里；仓库里只留必要的开发文档。
```

索引与检查更新的设计见 [更新检查](update.md)；发布流程在 `.github/workflows/release.yml` 头部注释里也有摘要。

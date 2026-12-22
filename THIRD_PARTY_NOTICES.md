# 第三方声明与许可边界（Third-Party Notices）

本文档用于维护 **逸输入法（YiIME）** 仓库的许可证台账与第三方致谢声明，配合单仓治理规范（[仓库重构.md](../../Todo/%E4%BB%93%E5%BA%93%E9%87%8D%E6%9E%84.md)）管理。

## 本项目许可证结构

- 主程序与核心 crate：`GPL-3.0-or-later`（见 [LICENSE](LICENSE)）
- 独立 UI/渲染双许可 crate：`yiime-render`、`bamboo-slip`（按各目录 `LICENSE.md` 双许可发布，禁止引入任何 `GPL-3.0-only` 源码）

## 设计借鉴与致谢

### 知意输入法（Zhiyi IME）
- **仓库地址**：https://github.com/dd1000001000/zhiyi_ime
- **许可证**：`GPL-3.0-only`
- **合规边界**：逸码仅在产品体验、排版参数、毛玻璃视觉原则、多语言轮换交互与插件安全边界上做**100% Rust 净室自研实现**，未复制、翻译或链接任何知意 `GPL-3.0-only` 源代码，亦不在本仓分发其词库衍生文件。
- **用户本机互通**：用户可在本机自行复用已安装的知意 `Apache-2.0` 模型文件，或使用 `yiime-dictionary::import::zhiyi` 本地导入转换个人 `user_*.tsv` / `.gloss` 文件供个人自用。

## 远程按需生态与计划接入的外部资产

以下资产不随轻量便携版或 Git 源码仓提交，仅通过 `assets/catalog/` 清单声明来源、固定 `SHA-256` 与许可证：

| 资产 / 来源 | 许可证 | 接入方式 | 备注 |
| :--- | :--- | :--- | :--- |
| `zhen-feather-1212` 等模型（知意 / 社区公开权重） | `Apache-2.0` | `assets/catalog/models/index.json` `external_urls` 外接 | 保持上游签名与固定 SHA-256 校验 |
| `OpenCC` 港台异体转换表（`ferrous-opencc` 等） | `Apache-2.0` | `yiime-core` 繁简转换 / 远程词包构建 | 保留版权声明 |
| `rime-cantonese` 粤拼词库（规划中） | `CC BY 4.0` | 远程按需语言包（不入便携包） | 需保留署名、来源与修改说明 |
| `msime-dictionary` 合规词包（`msime-dicts-v1`） | `CC BY 4.0` / `WTFPL` / `Apache-2.0` | `scripts/sync_msime_dicts.py` + `.github/workflows/sync-msime-dicts.yml` 按许可证分包同步 | 逐包保留上游 `NOTICE.md` 署名：`amzxyz/rime-wanxiang-data`、`modood/Administrative-divisions-of-China`、`KyleBing/rime-wubi86-jidian` |
| `assets/emoji/`（Unicode CLDR / Emoji 数据） | Unicode License | 随仓附带（见目录内 `LICENSE-unicode.txt`） | — |
| `assets/stroke/`（CNS11643 笔顺数据） | 见目录内 `LICENSE-CNS11643.txt` | 随仓附带 | — |

## 仓库管理约束

- 新接入任何第三方数据、词库、字体、主题或模型前，必须先在本文件登记来源 URL、许可证与分发边界。
- 严禁将大体积模型、全量词库、未授权字体或用户个人数据提交至 Git 主分支（`git clone` 目标体积 `< 30 MB`）。

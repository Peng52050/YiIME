<p align="center"><b>简体中文</b> · <a href="docs/i18n/README.zh-Hant.md">繁體中文</a> · <a href="docs/i18n/README.en.md">English</a> · <a href="docs/i18n/README.ja.md">日本語</a> · <a href="docs/i18n/README.es.md">Español</a> · <a href="docs/i18n/README.vi.md">Tiếng Việt</a> · <a href="docs/i18n/README.de.md">Deutsch</a></p>

<h1 align="center">逸输入法 YiIME</h1>

<p align="center">开源中文输入法，支持拼音、形码与离线整句。</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><strong>下载最新版</strong></a> ·
  <a href="https://peng52050.github.io/YiIME/Demo/">观看演示</a> ·
  <a href="docs/user/index.md">使用文档</a> ·
  <a href="https://github.com/Peng52050/YiIME/issues/new/choose">反馈问题</a>
</p>

<a name="功能介绍视频"></a>
<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><img src="Demo/intro-banner.png" alt="观看演示 · 一封读书会邀请 · Windows 便携版 · 02:08" width="100%"></a>
</p>

<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><strong>一封读书会邀请 · Windows 便携版</strong></a><br>
  中文旁白 · 中英字幕 · <a href="Demo/YiIME-intro.mp4">视频文件</a>
</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><img src="https://img.shields.io/github/v/release/Peng52050/YiIME?label=Release&amp;color=2563eb" alt="GitHub Releases"></a>
  <a href="https://github.com/Peng52050/YiIME/releases"><img src="https://img.shields.io/github/downloads/Peng52050/YiIME/total?label=Downloads&amp;color=087e8b" alt="GitHub Downloads"></a>
  <a href="https://github.com/Peng52050/YiIME/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Peng52050/YiIME/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-415879" alt="GPL-3.0-or-later"></a>
</p>

## 下载与开始使用

Windows 10 / 11 x64 用户可以从 [GitHub Releases](https://github.com/Peng52050/YiIME/releases/latest) 选择便携包。程序、方案与个人词库都保存在解压目录中。

| 推荐版本 | 适合的输入方式 |
| --- | --- |
| [**全量版**](https://github.com/Peng52050/YiIME/releases/latest) · `portable.zip` | 全拼、双拼、简拼。随附离线语言模型、通用大词库和部件反查库。 |
| [**精简版**](https://github.com/Peng52050/YiIME/releases/latest) · `portable-lite.zip` | 逸码、易码、奕码、五笔等形码。词库和模型可按需下载。 |

解压到固定目录，运行 `YiIME.exe`，点击「启用并注册输入法」，再按 <kbd>Win</kbd> + <kbd>空格</kbd> 切换到逸输入法。[便携版与迁移](docs/user/getting-started/portable.md) · [第一次输入](docs/user/getting-started/first-input.md) · [快捷键速查](docs/user/getting-started/keys.md)

<details>
<summary><strong>其他平台与官方发布渠道</strong></summary>

- [macOS 13+ 与 Windows 安装指南](docs/user/getting-started/install.md)
- [Linux](docs/user/platforms/linux.md) 支持 Fcitx5、IBus 与 Fcitx4，可查看 deb、rpm、AppImage 和源码安装说明。
- [Android 8.0+ 预览版](docs/user/platforms/android.md) 提供启用说明和 [arm64 源码构建指南](apps/android/README.md)。

各平台可用功能见[平台差异](docs/user/platforms/differences.md)。请从 [GitHub Releases](https://github.com/Peng52050/YiIME/releases) 或各版更新日志中列出的夸克网盘链接获取安装包，以对应版本的附件为准。项目尚未上架包管理器。

</details>

## 特色

### 连续打字，只改需要的字

试试输入 `jttqhh`，用简拼打出「今天天气很好」。遇到「市集」和「诗集」这样的同音词，在 Windows 开启逐字辅码后，选中待上屏的「市集」，按 <kbd>Shift</kbd> + <kbd>→</kbd> 定位「市」，再输入引导键和「诗」的辅码即可保留「集」。

[整句与纠错](docs/user/input/sentence.md) · [九套双拼与模糊音](docs/user/input/fuzzy-and-shuangpin.md) · [直接与间接辅码](docs/user/input/aux-code.md) · [五笔与混输](docs/user/input/wubi.md)

### 让方案和词库适合自己的习惯

| 想做什么 | 可以这样设置 |
| --- | --- |
| 沿用自己的方案 | 支持全拼、双拼、大千注音、粤拼、繁体输出和顶功方案。可导入兼容的 Rime 词典和配置项。[自定义方案](docs/user/advanced/custom-schemes.md) |
| 用两个字母打出店名 | 给「星野书社」设简码 `xy`，挑选全局或方案范围。[自定义短语](docs/user/personalize/phrases.md) |
| 让选词位置更稳定 | 关闭「系统词库自动调频排序」，按需造词、移动或置顶候选。[输入习惯](docs/user/personalize/habits.md) · [词库管理](docs/user/personalize/dictionaries.md) |
| 看清候选和来源 | 横排、竖排都能展开多行。可选择跟随系统切换深浅主题、内嵌首选或盲打，并为词库设置来源标记。[外观设置](docs/user/personalize/appearance.md) |
| 边写边查译词 | 在候选旁显示英语、日语、西班牙语、越南语或德语中的一种。[候选译词](docs/user/learning/translation.md) |
| 跨设备复制 | 在同一局域网内互传文字和图片。[同步剪贴板](docs/user/personalize/clipboard-sync.md) |

## 本地模型

全量版随附「含章·章句」。如果经常输入长句、人名或中英混排，可以在「智能模型」中选择适合的模型，在本机 CPU 上运行。扩展词库、方案与模型可按需获取。

<details>
<summary><strong>比较五种模型的用途、体积和额外内存</strong></summary>

| 模型 | 适用场景 | 模型体积 | 额外峰值内存 |
| --- | --- | ---: | ---: |
| 含章·章句 | 日常输入，三元统计模型 | 全量版随附 | 对照基线 |
| 知意·轻量 | 轻薄本，优先考虑响应速度 | 约 41 MB | 55–65 MB |
| 知意·均衡 | 日常长句，兼顾速度与选词 | 约 167 MB | 167–233 MB |
| 知意·高精 | 结合前文重排长句 | 约 194 MB | 214–265 MB |
| 含章·通变 | 由拼音直接生成文本，适合新词与中英混输 | 约 40 MB | 50–60 MB |

表中内存为相对「含章·章句」的逐键回放峰值增量。整机环境、词库和输入内容都会影响实际占用。[整句输入](docs/user/input/sentence.md) · [模型评测方法](docs/user/input/model-benchmark.md)

</details>

## 数据与隐私

- **本地输入**无需账号。拼音转换、词库查询、整句排序和习惯学习在设备上完成。可在设置中关闭或清空输入日志。
- **联网功能**包括检查更新、下载资源和自行配置的 WebDAV 同步。检查更新可以关闭。
- **AI 服务**默认关闭。启用后，当前输入及附近文字会直接发送给你配置的服务商。你也可以配置本机 Ollama 或 `llama-server`。[AI 服务说明](docs/user/cloud/index.md) · [隐私说明](docs/user/help/privacy.md)

## 文档、反馈与参与开发

[使用文档](docs/user/index.md) · [帮助中心](docs/user/help/index.md) · [反馈问题或建议](https://github.com/Peng52050/YiIME/issues/new/choose) · [开发文档](docs/) · [开发约定](docs/contributing.md)

逸输入法免费提供。代码采用 [GPL-3.0-or-later](LICENSE) 许可，项目名称与标志另行保留权利。随包数据的来源与许可见[数据来源清单](docs/design/landscape.md)和[第三方声明](THIRD_PARTY_NOTICES.md)。

## 引用说明与致谢

- 感谢 [青简输入法](https://gitee.com/qingjian-team/qingjian) 团队。逸输入法以青简的跨平台 Rust 引擎和自绘渲染框架为基础开发，遵循 GPL-3.0-or-later 协议。
- 感谢[知意输入法](https://github.com/dd1000001000/zhiyi_ime)及其作者提供并授权分发轻量、均衡、高精三档神经模型，以及章句静态语言模型的权重与训练成果。[模型仓库](https://github.com/dd1000001000/zhiyi_models)
- 感谢[水杉输入法](https://github.com/metasequoiaime/msime-windows)、[万象拼音](https://github.com/amzxyz/rime-wanxiang)、[《顶功·集萃》](https://github.com/tansongchen/ding) 和 [Rime](https://github.com/rime) 社区的开源贡献。

<details>
<summary>Star History</summary>

<p align="center">
  <a href="https://www.star-history.com/#Peng52050/YiIME&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date" alt="YiIME 的 GitHub Star 增长曲线" width="600">
    </picture>
  </a>
</p>

</details>

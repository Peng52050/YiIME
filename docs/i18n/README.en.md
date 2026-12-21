<p align="center"><a href="../../README.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <b>English</b> | <a href="README.ja.md">日本語</a> | <a href="README.es.md">Español</a> | <a href="README.vi.md">Tiếng Việt</a> | <a href="README.de.md">Deutsch</a></p>

<p align="center">
  <img src="../../assets/icon/yiime-mark.svg" alt="YiIME icon" height="108">
</p>

<h1 align="center">YiIME</h1>

<p align="center"><strong>Local intelligence. Precise sentences.</strong></p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><img src="https://img.shields.io/github/v/release/Peng52050/YiIME?label=stable" alt="stable release"></a>
  <a href="https://github.com/Peng52050/YiIME/releases"><img src="https://img.shields.io/github/downloads/Peng52050/YiIME/total?label=downloads" alt="GitHub downloads"></a>
  <a href="https://github.com/Peng52050/YiIME/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://img.shields.io/github/actions/workflow/status/Peng52050/YiIME/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="https://github.com/Peng52050/YiIME/stargazers"><img src="https://img.shields.io/github/stars/Peng52050/YiIME?style=flat&amp;label=Stars" alt="GitHub Stars"></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <a href="https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/getting-started/install.md"><img src="https://img.shields.io/badge/macOS-13%2B-blue?logo=apple&amp;logoColor=white" alt="macOS 13+"></a>
  <a href="https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/getting-started/install.md"><img src="https://img.shields.io/badge/Windows-10%2F11-blue?logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik0wIDBoMTEuNHYxMS40SDB6TTEyLjYgMEgyNHYxMS40SDEyLjZ6TTAgMTIuNmgxMS40VjI0SDB6TTEyLjYgMTIuNkgyNFYyNEgxMi42eiIvPjwvc3ZnPg==" alt="Windows 10/11"></a>
  <a href="https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/platforms/linux.md"><img src="https://img.shields.io/badge/Linux-Fcitx5%20%7C%20IBus%20%7C%20Fcitx4-blue?logo=linux&amp;logoColor=white" alt="Linux: Fcitx5, IBus, Fcitx4"></a>
  <a href="https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/platforms/android.md"><img src="https://img.shields.io/badge/Android-8.0%2B%20preview-lightgrey?logo=android&amp;logoColor=white" alt="Android 8.0+: preview"></a>
</p>


YiIME is an open-source, cross-platform smart pinyin input method. Sentences, corrections and learning all happen on your device: no account, and your typing is never uploaded.



<a href="https://peng52050.github.io/YiIME/demo.html" title="▶ Watch feature demo">
  <img src="../../Demo/video-cover.svg" alt="▶ Watch feature demo" width="640">
</a>

## Highlights

- **On-device sentence models**: two models that run fully offline, downloadable under "Experimental" in Settings. Zhiyi, trained and licensed by the author of [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime), reads the text before the cursor to pick the top candidate; Hanzhang Tongbian, trained by YiIME, writes whole sentences straight from the pinyin. See [Sentences, abbreviations and correction](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/input/sentence.md).
- **Sentences and correction**: sentence input, abbreviated pinyin, spelling correction and fuzzy pinyin.
- **Many ways to type**: full pinyin, nine double-pinyin schemes, Dachen Zhuyin, Wubi and auxiliary codes. See [Pinyin schemes and fuzzy pinyin](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/input/fuzzy-and-shuangpin.md) and [Wubi and mixed input](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/input/wubi.md).
- **Learns your habits**: words you pick, words you create and phrases you use often move up. See [Typing habits](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/personalize/habits.md).
- **Computer to phone**: copied text and images sync between devices on the same network, without going through a server. See [Clipboard sync over the local network](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/personalize/clipboard-sync.md).
- **Glosses beside candidates**: each candidate can carry one gloss in English, Japanese, Spanish, Vietnamese or German, or none at all. See [Glosses beside candidates](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/learning/translation.md).

## Download and get started

| Platform | Install |
|---|---|
| macOS 13+, Windows 10 / 11 | [Download the installer](https://github.com/Peng52050/YiIME/releases/latest); see [Installation](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/getting-started/install.md) for the steps |
| Linux | deb / rpm packages, AppImage or a source install; candidates use the Fcitx5, IBus or Fcitx4 candidate panel. See [Linux](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/platforms/linux.md) |
| Android 8.0+ | Preview. Download the arm64 APK from [GitHub Releases](https://github.com/Peng52050/YiIME/releases/latest); see [Android](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/platforms/android.md) for how to enable it, and [apps/android](../../apps/android/README.md) to build from source |

For what each platform supports, see [Platform differences](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/platforms/differences.md). Once installed, select YiIME in your system's input methods and start typing; for a first run, read [Your first input](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/getting-started/first-input.md). If you'd rather not install, there's also an [install-free Windows portable build](docs/user/getting-started/portable.md) — extract and run, with self-contained data.

**Official release channels**: these are the only ones for now; a "YiIME" from anywhere else isn't an official release.

- [The download page on the website](https://github.com/Peng52050/YiIME/releases/latest)
- [GitHub Releases](https://github.com/Peng52050/YiIME/releases)
- The Quark Drive link given in each version's changelog

YiIME isn't published in any package manager yet.

## Local models

Sentence conversion runs entirely on your device — no account, no network, no input ever sent out. A self-trained trigram model **Hanzhang Zhangju** ships in the package (zero extra download or memory). For better long-sentence and context accuracy, download optional local neural models under "Settings → Experiments"; all run offline on your CPU, no discrete GPU needed:

| Model | Strength | Size / extra memory | Best for |
|---|---|---|---|
| Hanzhang Zhangju (bundled) | Trigram, fastest, zero overhead | bundled / +0 MB | Older machines, pure-Wubi users |
| Zhiyi Feather | Context re-ranking, quickest response | ~41 MB / +55–65 MB | Thin laptops, battery life |
| Zhiyi Flash (recommended) | Balanced speed and accuracy | ~167 MB / +167–233 MB | 16 GB+ daily drivers |
| Zhiyi Pumpkin | Highest first-choice rate with context | ~194 MB / +214–265 MB | Ample hardware, top first-pass rate |
| Hanzhang Tongbian | P2C pinyin-to-text, no dictionary segmentation | ~40 MB / +50–60 MB | Out-of-dictionary words, mixed CN/EN, Shuangpin |

The three Zhiyi tiers are trained and licensed for YiIME by the author of [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime); Hanzhang Zhangju and Tongbian are trained by the YiIME team. Only one model is active at a time; turning them all off falls back to the bundled Hanzhang Zhangju. For how to choose, measured results and methodology, see [Sentence input](docs/user/input/sentence.md) and [Model benchmark](docs/user/input/model-benchmark.md).

## Data and privacy

- **No account, no telemetry, no servers of our own.**
- Pinyin conversion, the dictionary, local models and habit learning all run on your device; input volume and vocabulary records stay on this machine too. The input log can be turned off or cleared in Settings.
- Update checks ask the website for the release list and can be turned off in Settings.
- **AI services are off by default.** Once on, YiIME sends your current input and nearby text directly to the provider you configure yourself, never through YiIME; nothing is ever sent from password fields.

For what goes over the network and what is stored on this machine, see [Privacy](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/help/privacy.md).

## Docs, feedback and contributing

- [User docs](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/index.md): installation, settings, input, uninstall and FAQ.
- [Help center](https://github.com/Peng52050/YiIME/blob/main/docs/user/i18n/en/help/index.md): quick checks, privacy and data, feedback and uninstalling.
- [Report a problem or send a suggestion](https://github.com/Peng52050/YiIME/issues/new/choose); you can also join the [QQ beta group](https://qm.qq.com/q/jBvn2gGTxm).
- Want to contribute? Start from the [developer docs](../) and the [contributing guide](../contributing.md).

YiIME is free through the [official channel](https://github.com/Peng52050/YiIME/releases/latest). The code is licensed under [GPL-3.0-or-later](../../LICENSE); the project name and logo are not covered by the code license. Bundled data has its own sources and licenses — see the [data provenance list](../design/landscape.md).

**Thanks for model files**: Special thanks to [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime) and its author for generously providing and licensing the Zhiyi neural language model files (Feather / Flash / Pumpkin) and the zhangju n-gram static model (zhiyi-ngram-zh-1017) for YiIME distribution. These high-quality local models make on-device sentence input and neural re-ranking possible. Models are hosted at [zhiyi_models](https://github.com/dd1000001000/zhiyi_models); see the [data provenance list](../design/landscape.md) and [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md).

## Star History

<p align="center">
  <a href="https://www.star-history.com/#Peng52050/YiIME&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date" alt="YiIME GitHub star history" width="600">
    </picture>
  </a>
</p>

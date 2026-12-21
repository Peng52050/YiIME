<p align="center"><a href="../../README.md">简体中文</a> · <b>繁體中文</b> · <a href="README.en.md">English</a> · <a href="README.ja.md">日本語</a> · <a href="README.es.md">Español</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.de.md">Deutsch</a></p>

<h1 align="center">逸輸入法 YiIME</h1>

<p align="center">開源中文輸入法，支援拼音、形碼與本機整句輸入。</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><strong>下載最新版</strong></a> ·
  <a href="https://peng52050.github.io/YiIME/Demo/">觀看示範</a> ·
  <a href="../../docs/user/index.md">使用文件</a> ·
  <a href="https://github.com/Peng52050/YiIME/issues/new/choose">回報問題</a>
</p>

<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><img src="../../Demo/intro-banner.png" alt="觀看示範 · 一封讀書會邀請 · Windows 可攜版 · 02:08" width="100%"></a>
</p>

<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><strong>一封讀書會邀請 · Windows 可攜版</strong></a><br>
  中文旁白 · 中英字幕 · <a href="../../Demo/YiIME-intro.mp4">影片檔案</a>
</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><img src="https://img.shields.io/github/v/release/Peng52050/YiIME?label=Release&amp;color=2563eb" alt="GitHub Releases"></a>
  <a href="https://github.com/Peng52050/YiIME/releases"><img src="https://img.shields.io/github/downloads/Peng52050/YiIME/total?label=Downloads&amp;color=087e8b" alt="GitHub Downloads"></a>
  <a href="https://github.com/Peng52050/YiIME/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Peng52050/YiIME/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-415879" alt="GPL-3.0-or-later"></a>
</p>

## 下載與開始使用

| 輸入習慣 | Windows 版本 |
| --- | --- |
| 全拼、雙拼與整句輸入 | [`portable.zip`](https://github.com/Peng52050/YiIME/releases/latest) |
| 五筆、逸碼等形碼方案 | [`portable-lite.zip`](https://github.com/Peng52050/YiIME/releases/latest) |

Windows 10 / 11 x64 · [可攜版使用說明](../user/getting-started/portable.md) · [所有版本](https://github.com/Peng52050/YiIME/releases)

<details>
<summary>安裝與其他平台</summary>

| 平台 | 安裝 |
|---|---|
| macOS 13+、Windows 10 / 11 | [下載安裝檔](https://github.com/Peng52050/YiIME/releases)，安裝步驟見[安裝](https://github.com/Peng52050/YiIME/blob/main/docs/user/getting-started/install.md) |
| Linux | deb / rpm 套件、AppImage 或原始碼安裝，候選使用 Fcitx5、IBus 或 Fcitx4 的候選面板，見 [Linux](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/linux.md) |
| Android 8.0+ | 預覽版，arm64 的 APK 在 [GitHub Releases](https://github.com/Peng52050/YiIME/releases) 下載，啟用步驟見 [Android](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/android.md)，從原始碼建置見 [apps/android](../../apps/android/README.md) |

各平台有哪些功能見[平台差異](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/differences.md)。裝好後在系統的輸入法裡選取逸碼就能打字，第一次使用可以從[第一次輸入](https://github.com/Peng52050/YiIME/blob/main/docs/user/getting-started/first-input.md)讀起。

**官方發布管道**：目前只有以下幾個，其他地方的「逸碼」都不是官方發布的。

- [官網下載頁](https://github.com/Peng52050/YiIME/releases)
- [GitHub Releases](https://github.com/Peng52050/YiIME/releases)
- 每版更新日誌裡提供的夸克網盤連結

逸碼目前沒有上架任何套件管理器。

</details>

## 特色

- **端側整句模型**：兩款模型全程離線執行，可在設定的「實驗功能」裡下載。知意由[知意輸入法](https://github.com/dd1000001000/zhiyi_ime)的作者訓練並授權，結合游標前的文字挑選首選；含章·通變由逸碼自己訓練，依拼音直接生成整句。見[整句、簡拼與糾錯](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/sentence.md)。
- **整句與糾錯**：整句輸入、簡拼、拼字糾錯與模糊音。
- **多種打法**：全拼、九套雙拼、大千注音、五筆與輔碼，也可以[輸出繁體字](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/traditional.md)（台灣、香港或通用字形），見[拼音方案與模糊音](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/fuzzy-and-shuangpin.md)、[五筆與混輸](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/wubi.md)。
- **記住你的習慣**：選過的詞、自己造的詞與常用的搭配會排到前面，見[輸入習慣](https://github.com/Peng52050/YiIME/blob/main/docs/user/personalize/habits.md)。
- **電腦與手機互傳**：同一網路的裝置之間同步複製的文字和圖片，不經過伺服器，見[區域網路同步剪貼簿](https://github.com/Peng52050/YiIME/blob/main/docs/user/personalize/clipboard-sync.md)。
- **候選旁的譯詞**：候選字右側附一條英語、日語、西班牙語、越南語或德語的譯詞，也可以選擇不顯示，見[候選旁的譯詞](https://github.com/Peng52050/YiIME/blob/main/docs/user/learning/translation.md)。

## 資料與隱私

- **無需帳號，無統計回報，沒有自有伺服器。**
- 拼音轉換、詞庫、本機模型與輸入習慣的學習都在本機完成，輸入量與詞彙紀錄也只存在本機。輸入日誌可以在設定中關閉或清除。
- 檢查更新會向官網請求版本清單，可以在設定中關閉。
- **AI 服務預設關閉**。開啟後，逸碼把目前的輸入與附近的文字直接傳給你自行設定的服務供應商，不經過逸碼；密碼欄中從不傳送。

連網做什麼、在本機記了什麼，見[隱私](https://github.com/Peng52050/YiIME/blob/main/docs/user/help/privacy.md)。

## 文件、回饋與參與開發

- [使用說明](https://github.com/Peng52050/YiIME/blob/main/docs/user/index.md)：安裝、設定、輸入、解除安裝與常見問題。
- [回報問題或建議](https://github.com/Peng52050/YiIME/issues/new/choose)；也可以加入 [QQ 內測交流群](https://qm.qq.com/q/jBvn2gGTxm)。
- 想參與開發？從[開發文件](../)與[開發約定](../contributing.md)開始。

逸碼透過[官方管道](https://github.com/Peng52050/YiIME/releases/latest)免費提供。程式碼採用 [GPL-3.0-or-later](../../LICENSE) 授權；專案名稱與標誌不在程式碼授權範圍內。隨附資料各有其來源與授權，請見[資料來源清單](../design/landscape.md)。

**模型檔案貢獻**：**特別感謝 [知意輸入法](https://github.com/dd1000001000/zhiyi_ime) 及其作者**慷慨提供並授權逸輸入法分發**知意系列神經語言模型檔案**（輕量 Feather、均衡 Flash、高精 Pumpkin 三檔）與章句 n-gram 靜態語言模型（zhiyi-ngram-zh-1017）的權重與訓練成果。正是這些高品質本地模型，讓逸輸入法的端側整句與神經重排體驗得以實現。模型由 [zhiyi_models](https://github.com/dd1000001000/zhiyi_models) 倉庫託管，授權與出處見[資料來源清單](../design/landscape.md)與 [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md)。

<details>
<summary>Star History</summary>

<p align="center">
  <a href="https://www.star-history.com/#Peng52050/YiIME&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date" alt="逸碼的 GitHub Star 成長曲線" width="600">
    </picture>
  </a>
</p>

</details>

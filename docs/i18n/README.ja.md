<p align="center"><a href="../../README.md">简体中文</a> · <a href="README.zh-Hant.md">繁體中文</a> · <a href="README.en.md">English</a> · <b>日本語</b> · <a href="README.es.md">Español</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.de.md">Deutsch</a></p>

<h1 align="center">逸輸入法 YiIME</h1>

<p align="center">ピンインと字形による入力、端末内での文変換に対応したオープンソースの中国語入力システムです。</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><strong>ダウンロード</strong></a> ·
  <a href="https://peng52050.github.io/YiIME/Demo/">デモを見る</a> ·
  <a href="../../docs/user/index.md">使い方</a> ·
  <a href="https://github.com/Peng52050/YiIME/issues/new/choose">フィードバック</a>
</p>

<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><img src="../../Demo/intro-banner.png" alt="デモを見る · 読書会への招待状 · Windows ポータブル版 · 02:08" width="100%"></a>
</p>

<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><strong>読書会への招待状 · Windows ポータブル版</strong></a><br>
  中国語音声 · 中国語・英語字幕 · <a href="../../Demo/YiIME-intro.mp4">動画ファイル</a>
</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><img src="https://img.shields.io/github/v/release/Peng52050/YiIME?label=Release&amp;color=2563eb" alt="GitHub Releases"></a>
  <a href="https://github.com/Peng52050/YiIME/releases"><img src="https://img.shields.io/github/downloads/Peng52050/YiIME/total?label=Downloads&amp;color=087e8b" alt="GitHub Downloads"></a>
  <a href="https://github.com/Peng52050/YiIME/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Peng52050/YiIME/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-415879" alt="GPL-3.0-or-later"></a>
</p>

## ダウンロードと使い始め

| 入力方式 | Windows 版 |
| --- | --- |
| 全拼・双拼・文章入力 | [`portable.zip`](https://github.com/Peng52050/YiIME/releases/latest) |
| 五筆・逸碼などの字形入力 | [`portable-lite.zip`](https://github.com/Peng52050/YiIME/releases/latest) |

Windows 10 / 11 x64 · [ポータブル版の使い方](../user/getting-started/portable.md) · [リリース一覧](https://github.com/Peng52050/YiIME/releases)

<details>
<summary>インストールと他のプラットフォーム</summary>

| プラットフォーム | インストール |
|---|---|
| macOS 13+、Windows 10 / 11 | [インストーラーをダウンロード](https://github.com/Peng52050/YiIME/releases)。手順は[インストール](https://github.com/Peng52050/YiIME/blob/main/docs/user/getting-started/install.md)を参照 |
| Linux | deb / rpm パッケージ、AppImage、またはソースからインストール。候補は Fcitx5、IBus、Fcitx4 の候補パネルを使います。[Linux](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/linux.md)を参照 |
| Android 8.0+ | プレビュー版。arm64 の APK は [GitHub Releases](https://github.com/Peng52050/YiIME/releases) からダウンロード。有効にする手順は [Android](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/android.md)、ソースからのビルドは [apps/android](../../apps/android/README.md) を参照 |

各プラットフォームの対応機能は[プラットフォームごとの違い](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/differences.md)を参照してください。インストール後、システムの入力ソースで逸碼を選べばすぐに入力できます。初めての方は[はじめての入力](https://github.com/Peng52050/YiIME/blob/main/docs/user/getting-started/first-input.md)からどうぞ。

**公式の配布元**：現時点では次のものだけです。それ以外の場所で配布されている「逸碼」は公式のものではありません。

- [公式サイトのダウンロードページ](https://github.com/Peng52050/YiIME/releases)
- [GitHub Releases](https://github.com/Peng52050/YiIME/releases)
- 各バージョンの更新履歴に記載された Quark ドライブのリンク

逸碼は現在、どのパッケージマネージャーでも公開していません。

</details>

## 特長

- **端末上で動く文変換モデル**：完全にオフラインで動く 2 つのモデルを、設定の「実験的機能」からダウンロードできます。知意は[知意输入法](https://github.com/dd1000001000/zhiyi_ime)の作者が学習させ、提供を許諾したモデルで、カーソル前の文字を読んで第一候補を選びます。含章·通変は逸碼が独自に学習させたモデルで、ピンインから直接文を組み立てます。詳しくは[文の入力・略拼・修正](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/sentence.md)を参照してください。
- **文の入力と修正**：文単位の入力、略拼、スペル修正、あいまいピンイン。
- **多彩な入力方式**：全拼、9 種類の双拼、大千式注音、五筆、補助コード。[ピンイン方式とあいまい入力](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/fuzzy-and-shuangpin.md)、[五筆と混在入力](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/wubi.md)を参照してください。
- **使うほど手になじむ**：選んだ語、自分で作った語、よく使う組み合わせが上位に来ます。[入力の癖](https://github.com/Peng52050/YiIME/blob/main/docs/user/personalize/habits.md)を参照してください。
- **パソコンとスマホでやり取り**：同じネットワーク上のデバイス間で、コピーした文字や画像を同期します。サーバーは経由しません。[LAN でのクリップボード同期](https://github.com/Peng52050/YiIME/blob/main/docs/user/personalize/clipboard-sync.md)を参照してください。
- **候補の横の訳語**：候補の右側に英語・日本語・スペイン語・ベトナム語・ドイツ語のいずれかの訳語を 1 つ添えます。表示しないこともできます。[候補の横の訳語](https://github.com/Peng52050/YiIME/blob/main/docs/user/learning/translation.md)を参照してください。

## データとプライバシー

- **アカウント不要、利用統計の送信なし、自社サーバーなし。**
- ピンイン変換、辞書、ローカルモデル、入力の癖の学習はすべて端末上で行われ、入力量と語彙の記録も端末にだけ保存されます。入力ログは設定でオフにしたり消去したりできます。
- 更新の確認では公式サイトにバージョン一覧を問い合わせます。設定でオフにできます。
- **AI サービスは既定でオフ**です。オンにすると、逸碼は現在の入力と周辺の文字を、ご自身で設定したサービス事業者に直接送信します。逸碼を経由することはなく、パスワード欄からは決して送信しません。

ネットワークで何をしているか、端末に何を記録しているかは[プライバシー](https://github.com/Peng52050/YiIME/blob/main/docs/user/help/privacy.md)を参照してください。

## ドキュメント、フィードバック、開発への参加

- [ユーザードキュメント](https://github.com/Peng52050/YiIME/blob/main/docs/user/index.md)：インストール、設定、入力、アンインストール、よくある質問。
- [不具合の報告や提案](https://github.com/Peng52050/YiIME/issues/new/choose)。[QQ のベータ交流グループ](https://qm.qq.com/q/jBvn2gGTxm)にも参加できます。
- 開発に参加したい方は、[開発ドキュメント](../)と[開発の約束事](../contributing.md)から始めてください。

逸碼は[公式チャネル](https://github.com/Peng52050/YiIME/releases/latest)で無料で提供しています。コードは [GPL-3.0-or-later](../../LICENSE) ライセンスです。プロジェクト名とロゴはコードのライセンスに含まれません。同梱データにはそれぞれの出典とライセンスがあります。[データ出典一覧](../design/landscape.md)を参照してください。

**モデルファイルへの謝辞**：[知意输入法（Zhiyi IME）](https://github.com/dd1000001000/zhiyi_ime)とその作者の皆様が、知意ニューラル言語モデルファイル（Feather / Flash / Pumpkin の3段階）と章句 n-gram 静的言語モデル（zhiyi-ngram-zh-1017）の重みと学習成果を逸输入法へ提供・配布許諾されたことに、心より感謝いたします。これらの高品質なローカルモデルにより、端末上の文変換とニューラル再ランキングが実現しました。モデルは [zhiyi_models](https://github.com/dd1000001000/zhiyi_models) で管理されています。ライセンスと出典は[データ出典一覧](../design/landscape.md)と [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md) を参照してください。

<details>
<summary>Star History</summary>

<p align="center">
  <a href="https://www.star-history.com/#Peng52050/YiIME&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date" alt="逸碼の GitHub スター推移" width="600">
    </picture>
  </a>
</p>

</details>

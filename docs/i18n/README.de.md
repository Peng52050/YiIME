<p align="center"><a href="../../README.md">简体中文</a> · <a href="README.zh-Hant.md">繁體中文</a> · <a href="README.en.md">English</a> · <a href="README.ja.md">日本語</a> · <a href="README.es.md">Español</a> · <a href="README.vi.md">Tiếng Việt</a> · <b>Deutsch</b></p>

<h1 align="center">逸输入法 YiIME</h1>

<p align="center">Eine quelloffene chinesische Eingabemethode mit Pinyin, Formcodes und lokaler Satzvorhersage.</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><strong>Download</strong></a> ·
  <a href="https://peng52050.github.io/YiIME/Demo/">Demo ansehen</a> ·
  <a href="../../docs/user/index.md">Handbuch</a> ·
  <a href="https://github.com/Peng52050/YiIME/issues/new/choose">Feedback</a>
</p>

<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><img src="../../Demo/intro-banner.png" alt="Demo ansehen · Einladung zur Lesung · Portable Windows-Version · 02:08" width="100%"></a>
</p>

<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><strong>Einladung zur Lesung · Portable Windows-Version</strong></a><br>
  Mandarin · Chinesische und englische Untertitel · <a href="../../Demo/YiIME-intro.mp4">Videodatei</a>
</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><img src="https://img.shields.io/github/v/release/Peng52050/YiIME?label=Release&amp;color=2563eb" alt="GitHub Releases"></a>
  <a href="https://github.com/Peng52050/YiIME/releases"><img src="https://img.shields.io/github/downloads/Peng52050/YiIME/total?label=Downloads&amp;color=087e8b" alt="GitHub Downloads"></a>
  <a href="https://github.com/Peng52050/YiIME/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Peng52050/YiIME/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-415879" alt="GPL-3.0-or-later"></a>
</p>

## Herunterladen und loslegen

| Eingabemethode | Windows-Paket |
| --- | --- |
| Vollständiges Pinyin, Shuangpin und ganze Sätze | [`portable.zip`](https://github.com/Peng52050/YiIME/releases/latest) |
| Formcodes wie Wubi oder Yima | [`portable-lite.zip`](https://github.com/Peng52050/YiIME/releases/latest) |

Windows 10 / 11 x64 · [Tragbare Version](../user/getting-started/portable.md) · [Alle Versionen](https://github.com/Peng52050/YiIME/releases)

<details>
<summary>Installationshinweise und weitere Plattformen</summary>

| Plattform | Installation |
|---|---|
| macOS 13+, Windows 10 / 11 | [Installationsprogramm herunterladen](https://github.com/Peng52050/YiIME/releases); die Schritte stehen unter [Installation](https://github.com/Peng52050/YiIME/blob/main/docs/user/getting-started/install.md) |
| Linux | deb- / rpm-Pakete, AppImage oder Installation aus dem Quellcode; die Kandidaten nutzen das Kandidatenfenster von Fcitx5, IBus oder Fcitx4. Siehe [Linux](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/linux.md) |
| Android 8.0+ | Vorschau. Die arm64-APK gibt es unter [GitHub Releases](https://github.com/Peng52050/YiIME/releases); zum Aktivieren siehe [Android](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/android.md), zum Bauen aus dem Quellcode [apps/android](../../apps/android/README.md) |

Was jede Plattform unterstützt, steht unter [Unterschiede zwischen den Plattformen](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/differences.md). Wählen Sie nach der Installation YiIME in den Eingabequellen des Systems aus und tippen Sie los; für den Einstieg lesen Sie [Die erste Eingabe](https://github.com/Peng52050/YiIME/blob/main/docs/user/getting-started/first-input.md).

**Offizielle Veröffentlichungskanäle**: Derzeit gibt es nur diese; ein „YiIME“ von anderswo ist keine offizielle Veröffentlichung.

- [Die Download-Seite der Website](https://github.com/Peng52050/YiIME/releases)
- [GitHub Releases](https://github.com/Peng52050/YiIME/releases)
- Der Quark-Drive-Link im Änderungsprotokoll jeder Version

YiIME ist bisher in keinem Paketmanager veröffentlicht.

</details>

## Funktionen

- **Satzmodelle auf dem Gerät**: zwei Modelle, die vollständig offline laufen und sich in den Einstellungen unter „Experimentell“ herunterladen lassen. Zhiyi, trainiert und lizenziert vom Autor von [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime), liest den Text vor dem Cursor und wählt danach den ersten Kandidaten; Hanzhang Tongbian, von YiIME selbst trainiert, erzeugt ganze Sätze direkt aus dem Pinyin. Siehe [Sätze, Abkürzungen und Korrektur](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/sentence.md).
- **Sätze und Korrektur**: Satzeingabe, abgekürztes Pinyin, Rechtschreibkorrektur und unscharfes Pinyin.
- **Viele Eingabearten**: volles Pinyin, neun Shuangpin-Schemata, Dachen-Zhuyin, Wubi und Hilfscodes. Siehe [Pinyin-Schemata und unscharfes Pinyin](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/fuzzy-and-shuangpin.md) und [Wubi und gemischte Eingabe](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/wubi.md).
- **Lernt Ihre Gewohnheiten**: gewählte Wörter, selbst angelegte Wörter und häufige Wortverbindungen rücken nach vorn. Siehe [Tippgewohnheiten](https://github.com/Peng52050/YiIME/blob/main/docs/user/personalize/habits.md).
- **Vom Computer aufs Handy**: kopierter Text und Bilder werden zwischen Geräten im selben Netzwerk synchronisiert, ohne Umweg über einen Server. Siehe [Zwischenablage im lokalen Netzwerk synchronisieren](https://github.com/Peng52050/YiIME/blob/main/docs/user/personalize/clipboard-sync.md).
- **Übersetzungen neben den Kandidaten**: rechts neben jedem Kandidaten kann eine Übersetzung auf Englisch, Japanisch, Spanisch, Vietnamesisch oder Deutsch stehen – oder keine. Siehe [Übersetzungen neben den Kandidaten](https://github.com/Peng52050/YiIME/blob/main/docs/user/learning/translation.md).

## Daten und Datenschutz

- **Kein Konto, keine Telemetrie, keine eigenen Server.**
- Pinyin-Umwandlung, Wörterbuch, lokale Modelle und das Lernen Ihrer Gewohnheiten laufen auf Ihrem Gerät; Eingabemenge und Vokabelaufzeichnungen bleiben ebenfalls auf diesem Rechner. Das Eingabeprotokoll lässt sich in den Einstellungen ausschalten oder leeren.
- Die Update-Prüfung fragt die Versionsliste bei der Website ab und lässt sich in den Einstellungen ausschalten.
- **KI-Dienste sind standardmäßig aus.** Wenn Sie sie einschalten, sendet YiIME Ihre aktuelle Eingabe und den umgebenden Text direkt an den Anbieter, den Sie selbst eingerichtet haben – nie über YiIME; aus Passwortfeldern wird nie etwas gesendet.

Was über das Netzwerk geht und was auf diesem Rechner gespeichert wird, steht unter [Datenschutz](https://github.com/Peng52050/YiIME/blob/main/docs/user/help/privacy.md).

## Dokumentation, Feedback und Mitwirken

- [Benutzerdokumentation](https://github.com/Peng52050/YiIME/blob/main/docs/user/index.md): Installation, Einstellungen, Eingabe, Deinstallation und häufige Fragen.
- [Ein Problem melden oder einen Vorschlag machen](https://github.com/Peng52050/YiIME/issues/new/choose); Sie können auch der [QQ-Testgruppe](https://qm.qq.com/q/jBvn2gGTxm) beitreten.
- Sie möchten mitwirken? Beginnen Sie mit der [Entwicklerdokumentation](../) und den [Beitragsregeln](../contributing.md).

YiIME ist über den [offiziellen Kanal](https://github.com/Peng52050/YiIME/releases/latest) kostenlos erhältlich. Der Code steht unter der Lizenz [GPL-3.0-or-later](../../LICENSE); Projektname und Logo sind nicht von der Code-Lizenz umfasst. Mitgelieferte Daten haben eigene Quellen und Lizenzen – siehe die [Liste der Datenquellen](../design/landscape.md).

**Dank für die Modelldateien**: Besonderer Dank an [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime) und seine Autoren für die großzügige Bereitstellung und Lizenzierung der Zhiyi-Neuronalmodelle (Feather / Flash / Pumpkin) und des Zhangju-n-gram-Statikmodells (zhiyi-ngram-zh-1017) zur Verteilung mit YiIME. Diese hochwertigen lokalen Modelle ermöglichen die geräteinterne Satzbildung und neuronale Umordnung. Die Modelle werden im Repository [zhiyi_models](https://github.com/dd1000001000/zhiyi_models) gehostet; Lizenz und Quellen siehe [Datenquellenliste](../design/landscape.md) und [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md).

<details>
<summary>Star History</summary>

<p align="center">
  <a href="https://www.star-history.com/#Peng52050/YiIME&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date" alt="GitHub-Stern-Verlauf von YiIME" width="600">
    </picture>
  </a>
</p>

</details>

<p align="center"><a href="../../README.md">简体中文</a> · <a href="README.zh-Hant.md">繁體中文</a> · <a href="README.en.md">English</a> · <a href="README.ja.md">日本語</a> · <b>Español</b> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.de.md">Deutsch</a></p>

<h1 align="center">逸输入法 YiIME</h1>

<p align="center">Método de entrada de chino de código abierto con pinyin, códigos de forma y predicción local de frases.</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><strong>Descargar</strong></a> ·
  <a href="https://peng52050.github.io/YiIME/Demo/">Ver demo</a> ·
  <a href="../../docs/user/index.md">Guía de uso</a> ·
  <a href="https://github.com/Peng52050/YiIME/issues/new/choose">Comentarios</a>
</p>

<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><img src="../../Demo/intro-banner.png" alt="Ver demo · Una invitación al club de lectura · Windows portátil · 02:08" width="100%"></a>
</p>

<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><strong>Una invitación al club de lectura · Windows portátil</strong></a><br>
  Audio en mandarín · Subtítulos en chino e inglés · <a href="../../Demo/YiIME-intro.mp4">Archivo de vídeo</a>
</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><img src="https://img.shields.io/github/v/release/Peng52050/YiIME?label=Release&amp;color=2563eb" alt="GitHub Releases"></a>
  <a href="https://github.com/Peng52050/YiIME/releases"><img src="https://img.shields.io/github/downloads/Peng52050/YiIME/total?label=Downloads&amp;color=087e8b" alt="GitHub Downloads"></a>
  <a href="https://github.com/Peng52050/YiIME/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Peng52050/YiIME/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-415879" alt="GPL-3.0-or-later"></a>
</p>

## Descarga y primeros pasos

| Método de entrada | Paquete para Windows |
| --- | --- |
| Pinyin, Shuangpin y frases completas | [`portable.zip`](https://github.com/Peng52050/YiIME/releases/latest) |
| Códigos de forma como Wubi y Yima | [`portable-lite.zip`](https://github.com/Peng52050/YiIME/releases/latest) |

Windows 10 / 11 x64 · [Guía de la versión portátil](../user/getting-started/portable.md) · [Todas las versiones](https://github.com/Peng52050/YiIME/releases)

<details>
<summary>Instalación y otras plataformas</summary>

| Plataforma | Instalación |
|---|---|
| macOS 13+, Windows 10 / 11 | [Descarga el instalador](https://github.com/Peng52050/YiIME/releases); los pasos están en [Instalación](https://github.com/Peng52050/YiIME/blob/main/docs/user/getting-started/install.md) |
| Linux | Paquetes deb / rpm, AppImage o instalación desde el código fuente; los candidatos usan el panel de Fcitx5, IBus o Fcitx4. Consulta [Linux](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/linux.md) |
| Android 8.0+ | Versión preliminar. Descarga el APK arm64 en [GitHub Releases](https://github.com/Peng52050/YiIME/releases); para activarlo consulta [Android](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/android.md) y, para compilarlo desde el código fuente, [apps/android](../../apps/android/README.md) |

Lo que admite cada plataforma está en [Diferencias entre plataformas](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/differences.md). Tras instalarlo, selecciona YiIME entre los métodos de entrada del sistema y empieza a escribir; si es la primera vez, empieza por [Tu primera entrada](https://github.com/Peng52050/YiIME/blob/main/docs/user/getting-started/first-input.md).

**Canales oficiales de publicación**: por ahora solo son estos; un «YiIME» de cualquier otro sitio no es una versión oficial.

- [La página de descargas del sitio web](https://github.com/Peng52050/YiIME/releases)
- [GitHub Releases](https://github.com/Peng52050/YiIME/releases)
- El enlace de Quark Drive que aparece en el registro de cambios de cada versión

YiIME aún no está publicado en ningún gestor de paquetes.

</details>

## Lo más destacado

- **Modelos de frases en el dispositivo**: dos modelos que funcionan totalmente sin conexión y se descargan en «Experimental» de los ajustes. Zhiyi, entrenado y cedido bajo licencia por el autor de [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime), lee el texto anterior al cursor para elegir el primer candidato; Hanzhang Tongbian, entrenado por YiIME, genera frases enteras directamente a partir del pinyin. Consulta [Frases, abreviaturas y corrección](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/sentence.md).
- **Frases y corrección**: entrada de frases completas, pinyin abreviado, corrección ortográfica y pinyin difuso.
- **Muchas formas de escribir**: pinyin completo, nueve esquemas de doble pinyin, zhuyin Dachen, Wubi y códigos auxiliares. Consulta [Esquemas de pinyin y pinyin difuso](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/fuzzy-and-shuangpin.md) y [Wubi y entrada mixta](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/wubi.md).
- **Aprende tus hábitos**: las palabras que eliges, las que creas y las combinaciones que usas a menudo suben de posición. Consulta [Hábitos de escritura](https://github.com/Peng52050/YiIME/blob/main/docs/user/personalize/habits.md).
- **Del ordenador al móvil**: el texto y las imágenes copiados se sincronizan entre dispositivos de la misma red, sin pasar por ningún servidor. Consulta [Sincronizar el portapapeles en la red local](https://github.com/Peng52050/YiIME/blob/main/docs/user/personalize/clipboard-sync.md).
- **Traducciones junto a los candidatos**: cada candidato puede llevar una traducción en inglés, japonés, español, vietnamita o alemán, o ninguna. Consulta [Traducciones junto a los candidatos](https://github.com/Peng52050/YiIME/blob/main/docs/user/learning/translation.md).

## Datos y privacidad

- **Sin cuenta, sin telemetría, sin servidores propios.**
- La conversión de pinyin, el diccionario, los modelos locales y el aprendizaje de tus hábitos se ejecutan en tu dispositivo; el volumen escrito y el registro de vocabulario también se quedan en este equipo. El registro de entrada se puede desactivar o borrar en los ajustes.
- La búsqueda de actualizaciones pide la lista de versiones al sitio web y se puede desactivar en los ajustes.
- **Los servicios de IA están desactivados por defecto.** Si los activas, YiIME envía tu entrada actual y el texto cercano directamente al proveedor que tú mismo configures, sin pasar por YiIME; nunca se envía nada desde campos de contraseña.

Qué se envía por la red y qué se guarda en este equipo: consulta [Privacidad](https://github.com/Peng52050/YiIME/blob/main/docs/user/help/privacy.md).

## Documentación, comentarios y cómo contribuir

- [Documentación de usuario](https://github.com/Peng52050/YiIME/blob/main/docs/user/index.md): instalación, ajustes, entrada, desinstalación y preguntas frecuentes.
- [Informa de un problema o envía una sugerencia](https://github.com/Peng52050/YiIME/issues/new/choose); también puedes unirte al [grupo de pruebas en QQ](https://qm.qq.com/q/jBvn2gGTxm).
- ¿Quieres contribuir? Empieza por la [documentación para desarrolladores](../) y la [guía de contribución](../contributing.md).

YiIME es gratuito a través del [canal oficial](https://github.com/Peng52050/YiIME/releases/latest). El código se distribuye bajo la licencia [GPL-3.0-or-later](../../LICENSE); el nombre y el logotipo del proyecto no están cubiertos por la licencia del código. Los datos incluidos tienen sus propias fuentes y licencias; consulta la [lista de procedencia de datos](../design/landscape.md).

**Agradecimiento por los archivos de modelo**: Un agradecimiento especial a [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime) y su autor por proporcionar y autorizar generosamente la distribución de los archivos de modelos neuronales Zhiyi (Feather / Flash / Pumpkin) y el modelo estático n-gram de Zhangju (zhiyi-ngram-zh-1017) para YiIME. Estos modelos locales de alta calidad hacen posible la entrada de frases en el dispositivo y la reclasificación neuronal. Los modelos están alojados en [zhiyi_models](https://github.com/dd1000001000/zhiyi_models); licencias y fuentes en la [lista de procedencia de datos](../design/landscape.md) y [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md).

<details>
<summary>Star History</summary>

<p align="center">
  <a href="https://www.star-history.com/#Peng52050/YiIME&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date" alt="Evolución de estrellas de YiIME en GitHub" width="600">
    </picture>
  </a>
</p>

</details>

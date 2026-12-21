<p align="center"><a href="../../README.md">简体中文</a> · <a href="README.zh-Hant.md">繁體中文</a> · <a href="README.en.md">English</a> · <a href="README.ja.md">日本語</a> · <a href="README.es.md">Español</a> · <b>Tiếng Việt</b> · <a href="README.de.md">Deutsch</a></p>

<h1 align="center">逸输入法 YiIME</h1>

<p align="center">Bộ gõ tiếng Trung mã nguồn mở hỗ trợ pinyin, mã hình và dự đoán câu trên thiết bị.</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><strong>Tải xuống</strong></a> ·
  <a href="https://peng52050.github.io/YiIME/Demo/">Xem video</a> ·
  <a href="../../docs/user/index.md">Hướng dẫn</a> ·
  <a href="https://github.com/Peng52050/YiIME/issues/new/choose">Góp ý</a>
</p>

<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><img src="../../Demo/intro-banner.png" alt="Xem video · Lời mời đến buổi đọc thơ · Bản di động cho Windows · 02:08" width="100%"></a>
</p>

<p align="center">
  <a href="https://peng52050.github.io/YiIME/Demo/"><strong>Lời mời đến buổi đọc thơ · Bản di động cho Windows</strong></a><br>
  Thuyết minh tiếng Trung · Phụ đề Trung và Anh · <a href="../../Demo/YiIME-intro.mp4">Tệp video</a>
</p>

<p align="center">
  <a href="https://github.com/Peng52050/YiIME/releases/latest"><img src="https://img.shields.io/github/v/release/Peng52050/YiIME?label=Release&amp;color=2563eb" alt="GitHub Releases"></a>
  <a href="https://github.com/Peng52050/YiIME/releases"><img src="https://img.shields.io/github/downloads/Peng52050/YiIME/total?label=Downloads&amp;color=087e8b" alt="GitHub Downloads"></a>
  <a href="https://github.com/Peng52050/YiIME/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Peng52050/YiIME/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-415879" alt="GPL-3.0-or-later"></a>
</p>

## Tải về và bắt đầu sử dụng

| Kiểu gõ | Gói Windows |
| --- | --- |
| Pinyin, Shuangpin và nhập cả câu | [`portable.zip`](https://github.com/Peng52050/YiIME/releases/latest) |
| Mã hình như Wubi và Yima | [`portable-lite.zip`](https://github.com/Peng52050/YiIME/releases/latest) |

Windows 10 / 11 x64 · [Hướng dẫn bản di động](../user/getting-started/portable.md) · [Các bản phát hành](https://github.com/Peng52050/YiIME/releases)

<details>
<summary>Cài đặt và các nền tảng khác</summary>

| Nền tảng | Cài đặt |
|---|---|
| macOS 13+, Windows 10 / 11 | [Tải bộ cài](https://github.com/Peng52050/YiIME/releases); các bước xem [Cài đặt](https://github.com/Peng52050/YiIME/blob/main/docs/user/getting-started/install.md) |
| Linux | Gói deb / rpm, AppImage hoặc cài từ mã nguồn; từ gợi ý dùng bảng gợi ý của Fcitx5, IBus hoặc Fcitx4. Xem [Linux](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/linux.md) |
| Android 8.0+ | Bản xem trước. Tải APK arm64 tại [GitHub Releases](https://github.com/Peng52050/YiIME/releases); cách bật xem [Android](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/android.md), build từ mã nguồn xem [apps/android](../../apps/android/README.md) |

Mỗi nền tảng hỗ trợ những gì, xem [Khác biệt giữa các nền tảng](https://github.com/Peng52050/YiIME/blob/main/docs/user/platforms/differences.md). Cài xong, chọn YiIME trong danh sách bộ gõ của hệ thống là có thể gõ; lần đầu sử dụng, bạn có thể đọc [Lần nhập đầu tiên](https://github.com/Peng52050/YiIME/blob/main/docs/user/getting-started/first-input.md).

**Kênh phát hành chính thức**: hiện chỉ có các kênh dưới đây; «YiIME» ở bất kỳ nơi nào khác đều không phải bản phát hành chính thức.

- [Trang tải về trên website](https://github.com/Peng52050/YiIME/releases)
- [GitHub Releases](https://github.com/Peng52050/YiIME/releases)
- Liên kết Quark Drive ghi trong nhật ký thay đổi của từng phiên bản

YiIME hiện chưa có trên bất kỳ trình quản lý gói nào.

</details>

## Điểm nổi bật

- **Mô hình ghép câu trên thiết bị**: hai mô hình chạy hoàn toàn ngoại tuyến, tải về trong mục «Thử nghiệm» của phần cài đặt. Zhiyi do tác giả của [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime) huấn luyện và cấp phép, đọc phần chữ trước con trỏ để chọn từ gợi ý đầu tiên; Hanzhang Tongbian do YiIME tự huấn luyện, tạo cả câu trực tiếp từ pinyin. Xem [Ghép câu, viết tắt và sửa lỗi](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/sentence.md).
- **Ghép câu và sửa lỗi**: gõ cả câu, pinyin viết tắt, sửa lỗi chính tả và pinyin gần đúng.
- **Nhiều kiểu gõ**: pinyin đầy đủ, chín kiểu song bính, chú âm Đại Thiên, Ngũ Bút và mã phụ. Xem [Kiểu pinyin và pinyin gần đúng](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/fuzzy-and-shuangpin.md), [Ngũ Bút và gõ kết hợp](https://github.com/Peng52050/YiIME/blob/main/docs/user/input/wubi.md).
- **Nhớ thói quen của bạn**: những từ bạn đã chọn, từ bạn tự tạo và các cụm hay dùng sẽ được xếp lên trước. Xem [Thói quen gõ](https://github.com/Peng52050/YiIME/blob/main/docs/user/personalize/habits.md).
- **Máy tính và điện thoại**: chữ và hình ảnh đã sao chép được đồng bộ giữa các thiết bị trong cùng mạng, không qua máy chủ. Xem [Đồng bộ bộ nhớ tạm qua mạng cục bộ](https://github.com/Peng52050/YiIME/blob/main/docs/user/personalize/clipboard-sync.md).
- **Bản dịch cạnh từ gợi ý**: bên phải mỗi từ gợi ý có thể kèm một bản dịch tiếng Anh, Nhật, Tây Ban Nha, Việt hoặc Đức, hoặc không hiển thị. Xem [Bản dịch cạnh từ gợi ý](https://github.com/Peng52050/YiIME/blob/main/docs/user/learning/translation.md).

## Dữ liệu và quyền riêng tư

- **Không cần tài khoản, không gửi số liệu thống kê, không có máy chủ riêng.**
- Chuyển đổi pinyin, từ điển, mô hình cục bộ và việc học thói quen gõ đều chạy trên thiết bị của bạn; lượng chữ đã gõ và nhật ký từ vựng cũng chỉ lưu trên máy này. Nhật ký nhập có thể tắt hoặc xóa trong phần cài đặt.
- Kiểm tra cập nhật sẽ hỏi website danh sách phiên bản, có thể tắt trong phần cài đặt.
- **Dịch vụ AI mặc định tắt.** Khi bật, YiIME gửi nội dung đang nhập và văn bản xung quanh trực tiếp đến nhà cung cấp do chính bạn cấu hình, không đi qua YiIME; không bao giờ gửi gì từ ô mật khẩu.

YiIME kết nối mạng để làm gì và lưu gì trên máy, xem [Quyền riêng tư](https://github.com/Peng52050/YiIME/blob/main/docs/user/help/privacy.md).

## Tài liệu, góp ý và tham gia phát triển

- [Tài liệu người dùng](https://github.com/Peng52050/YiIME/blob/main/docs/user/index.md): cài đặt, thiết lập, nhập liệu, gỡ cài đặt và câu hỏi thường gặp.
- [Báo lỗi hoặc góp ý](https://github.com/Peng52050/YiIME/issues/new/choose); bạn cũng có thể tham gia [nhóm thử nghiệm trên QQ](https://qm.qq.com/q/jBvn2gGTxm).
- Muốn tham gia phát triển? Hãy bắt đầu từ [tài liệu dành cho nhà phát triển](../) và [quy ước phát triển](../contributing.md).

YiIME được cung cấp miễn phí qua [kênh chính thức](https://github.com/Peng52050/YiIME/releases/latest). Mã nguồn được cấp phép theo [GPL-3.0-or-later](../../LICENSE); tên dự án và logo không nằm trong giấy phép mã nguồn. Dữ liệu đi kèm có nguồn gốc và giấy phép riêng, xem [danh sách nguồn dữ liệu](../design/landscape.md).

**Lời cảm ơn về tệp mô hình**: Đặc biệt cảm ơn [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime) và tác giả đã rộng rãi cung cấp và cấp phép phân phối các tệp mô hình ngôn ngữ thần kinh Zhiyi (Feather / Flash / Pumpkin) và mô hình tĩnh n-gram Zhangju (zhiyi-ngram-zh-1017) cho YiIME. Những mô hình cục bộ chất lượng cao này giúp hiện thực hóa nhập câu và xếp lại thần kinh ngay trên thiết bị. Mô hình được lưu tại [zhiyi_models](https://github.com/dd1000001000/zhiyi_models); giấy phép và nguồn gốc xem [danh sách nguồn dữ liệu](../design/landscape.md) và [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md).

<details>
<summary>Star History</summary>

<p align="center">
  <a href="https://www.star-history.com/#Peng52050/YiIME&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=Peng52050/YiIME&type=Date" alt="Biểu đồ số sao GitHub của YiIME" width="600">
    </picture>
  </a>
</p>

</details>

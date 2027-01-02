<div align="center">

<img src="docs/mockup/assets/pilune.svg" width="96" alt="">

# Pilune

**Thanh thay taskbar cho Windows 11: nhanh và đẹp.<br>Dành cho tất cả những ai thích tuỳ biến taskbar.**

[![Build](https://github.com/JunnDung/pilune/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JunnDung/pilune/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-e09a78)](LICENSE)
![Windows 11](https://img.shields.io/badge/Windows-11-2b7de9)
![Rust](https://img.shields.io/badge/Rust-stable-b7410e)
[![Good first issues](https://img.shields.io/github/issues/JunnDung/pilune/good%20first%20issue?label=good%20first%20issues&color=7057ff)](https://github.com/JunnDung/pilune/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)

[Trang web](https://junndung.github.io/pilune/vi/) · [Tải và cài](#tải-và-cài) · [Tính năng](#tính-năng) · [Đóng góp](CONTRIBUTING.md) · [Plugin](docs/plugins.md) · [English](README.md)

</div>

<a href="docs/media/pilune.mp4"><img src="docs/media/pilune.avif" width="100%" alt="Phim ba phút về những gì Pilune làm được: pill, màu lấy từ hình nền, lời bài hát, trả lời tin nhắn, Start, Alt+Tab, bố cục cửa sổ, cử chỉ touchpad, Control Center, clipboard, chụp màn hình, tệp, tập trung, quản lý tác vụ, dọn máy, 49 widget, 29 plugin, chủ đề và cài đặt"></a>

<div align="center"><a href="docs/media/pilune.mp4">Xem phim có tiếng</a> (3:12)</div>

> [!NOTE]
> Pilune còn mới. Bản này đang chạy trên máy người viết nhưng chưa thử trên nhiều máy khác. Nếu gặp lỗi, bạn [báo giúp](https://github.com/JunnDung/pilune/issues/new/choose) nhé. Một lệnh là taskbar Windows trở lại bất cứ lúc nào.

## Vì sao có Pilune

Taskbar Windows cho biết app nào đang mở. Pilune cho biết thêm bạn đang làm gì: bài hát và lời, hẹn giờ, cuộc họp sắp tới, tin nhắn trả lời được mà không phải rời việc đang làm.

Pilune dành cho mọi người muốn có một thanh taskbar theo ý mình. Bạn chọn mép màn hình, hình dáng, màu sắc, tiện ích và việc của từng cú bấm, phần nào không cần thì tắt đi. Lúc mới cài, thanh rất gọn: chỉ có Start, app của bạn và các biểu tượng trạng thái.

App viết hoàn toàn bằng Rust, vẽ qua Direct2D và Windows.UI.Composition, không dùng Electron hay web view.

Khi dùng hằng ngày trên máy phát triển, thanh giữ **35 MB** bộ nhớ riêng lúc mới mở và **45 tới 47 MB** sau một giờ. Đo thử một phút, Pilune dùng chừng **0,1 %** CPU 16 luồng, còn trung bình từ lúc mở là 0,27 %.

## Tính năng

Mọi đoạn động dưới đây là giao diện do chính Pilune vẽ ra. Gần như mọi thứ đều tắt, dời hoặc ẩn được trong Cài đặt. Tính năng cần tài khoản hay công cụ mà máy bạn chưa có thì không hiện ra làm phiền.

|  |  |
|---|---|
| **Dùng hằng ngày** | [Thanh](#thanh) · [Pill](#pill) · [Nhạc và lời bài hát](#nhạc-và-lời-bài-hát) · [Thông báo](#thông-báo) · [Start](#start) · [Alt+Tab và bố cục cửa sổ](#alttab-và-bố-cục-cửa-sổ) · [Control Center](#control-center) · [Kho tạm](#kho-tạm) · [Chụp màn hình và ảnh](#chụp-màn-hình-và-ảnh) · [File và tải xuống](#file-và-tải-xuống) |
| **Theo ý bạn** | [Chủ đề và hình nền](#chủ-đề-và-hình-nền) · [Cài đặt](#cài-đặt) |
| **Thời gian và kế hoạch** | [Tập trung và thời gian](#tập-trung-và-thời-gian) · [Lịch, thư và gói đăng ký](#lịch-thư-và-gói-đăng-ký) |
| **Chăm sóc máy** | [Trình quản lý tác vụ](#trình-quản-lý-tác-vụ) · [Dọn máy](#dọn-máy) |
| **Công cụ khác** | [Hỏi AI](#hỏi-ai) · [Terminal](#terminal) · [Lập trình](#lập-trình) |
| **Tiện ích và plugin** | [Đủ 60 tiện ích](#đủ-60-tiện-ích) · [Đủ 54 plugin](#đủ-54-plugin) |
| **Phím tắt, riêng tư và khôi phục** | [Phím tắt](#phím-tắt) · [Riêng tư và khôi phục](#riêng-tư-và-khôi-phục) |

### Dùng hằng ngày

#### Thanh

<img src="docs/media/bar.webp" width="100%" alt="Xem trước cửa sổ, menu của app, khay hệ thống và menu nhanh">

- Thay taskbar Windows ở bất kỳ mép nào, mỗi màn hình chọn một vị trí riêng. Hiện thanh trên mọi màn hình hoặc chỉ những màn hình bạn chọn, ví dụ chỉ màn hình phụ. Ở mép giáp màn hình khác, dừng chuột ở hai pixel cuối trước khi đi qua để gọi thanh đang ẩn. Mỗi màn hình có thể chỉ hiện app của mình.
- Nổi cách mép, hoặc dính vào mép với tai thỏ như MacBook. Pill nằm bên trái, giữa hay bên phải thanh, xen giữa các widget bạn chọn, tách riêng hoặc dời sang mép đối diện.
- Chỉnh chiều cao, chiều rộng, độ đục và độ bo góc của thanh. Cửa sổ phóng to cạnh thanh nổi cũng bo góc được.
- App ghim và app đang mở với icon thật. Phóng to khi rê chuột, hiện tên, mỗi cửa sổ một icon, đánh dấu app không phản hồi, đổi icon tuỳ ý.
- Chọn **Chỉ icon này** để phóng to icon dưới con trỏ mà không đẩy các icon bên cạnh.
- Thả file lên icon để mở bằng app đó. Giữ file trên icon để đưa cửa sổ ra trước. Nếu app có nhiều cửa sổ, giữ file trên hình xem trước của cửa sổ cần dùng rồi kéo vào trong.
- Chọn **Đang dùng** để thanh đi theo cửa sổ đang hoạt động. Rê chuột sát mép màn hình khác để gọi thanh ra tạm thời. Khoảng trống dành cho thanh vẫn giữ nguyên.
- Có thể cho thanh chuyển sang nền đặc khi có cửa sổ phóng to trên màn hình đó. Khi thu nhỏ cửa sổ, thanh trở về nền cũ.
- Xem trước cửa sổ khi rê chuột, kể cả cửa sổ đang thu nhỏ. Bật **Xem cả cửa sổ** để thấy cửa sổ đúng chỗ của nó khi dừng chuột trên hình xem trước. Kéo để đổi chỗ, hoặc thả app vào nhóm có tên rồi mở cả nhóm. Bấm vào app để thu nhỏ hoặc mở lại, làm được với mọi cửa sổ của app.
- Ghim thư mục cạnh app: thả vào chỗ trống trên thanh, rồi bấm để xem file mới nhất, mở hoặc kéo ra ngoài.
- Icon app hiện số tin chưa đọc. Trình duyệt có nhiều hồ sơ thì hiện ảnh của từng hồ sơ.
- Đặt tiện ích ở bốn khu trên thanh và khoá lại cho khỏi kéo nhầm. Hàng app nằm ở đầu, giữa, cuối, hoặc chỗ bất kỳ theo thanh trượt.
- Menu của app: các tác vụ trong Jump List của chính app đó, mở cửa sổ mới, chạy quyền quản trị, mở vị trí file, ghim, ẩn, giữ cửa sổ luôn ở trên cùng, chuyển sang màn hình khác, gỡ cài đặt, đóng hết cửa sổ, buộc thoát.
- Khay hệ thống riêng. Icon có thể ẩn, luôn hiện hoặc chọn bằng phím mũi tên.
- Cho biết app nào đang dùng micro hoặc camera.
- Số CPU, GPU, bộ nhớ và ổ đĩa có thể ẩn đi, chỉ hiện khi vượt mức bạn đặt.
- Biểu tượng Wi-Fi, âm thanh, pin, bàn phím và thông báo. Ẩn cái nào cũng được, và xếp theo thứ tự bạn thích. Bấm vào ngôn ngữ nhập để đổi cho mọi app. Bộ gõ như UniKey, EVKey, OpenKey nằm sẵn trên thanh với icon gốc của nó.
- Tự ẩn: không bao giờ, luôn luôn, khi có cửa sổ phóng to hoặc khi có cửa sổ đè lên. Khi phát nhạc hoặc video, pill tự ẩn có thể luôn hiện, hiện thoáng qua lúc đổi bài, hoặc không tự hiện. Video trong trình duyệt có thể không lên pill. Bấm chuột phải vào thanh để bật hoặc tắt tự ẩn.
- Trong app toàn màn hình, thanh ẩn hẳn, hoặc hiện khi chạm mép 0,3 giây mà không cướp phím của game.
- Lăn chuột trên app đang phát để chỉnh âm lượng, thêm Ctrl để chỉnh độ sáng, thêm Shift để đi từng 1 %. Con lăn và touchpad có thể đảo chiều riêng.
- Wi-Fi, âm thanh, pin và ngày giờ có thể mở thẳng mục của mình. Bật trong Cài đặt.
- Bấm đúp hoặc bấm chuột giữa vào chỗ trống để hiện desktop, mở Tác vụ, tắt tiếng, chụp màn hình, mở Start hoặc ẩn thanh.
- Trong phần **Màn hình**, chọn thao tác cho từng góc rồi giữ con trỏ ở đó một lát để chạy. Các góc tạm tắt khi toàn màn hình và tại nơi nối hai màn hình.
- Đồng hồ 12 hoặc 24 giờ, có giây, thứ, âm lịch, nhiều kiểu ngày, một hoặc hai dòng. Kiểu 12 hoặc 24 giờ cũng áp dụng cho tiện ích, lời nhắc và Cài đặt.
- Nút lệnh của riêng bạn, dùng được đường dẫn dự án đang mở.
- Không gian làm việc thử nghiệm, có thể tự xếp cửa sổ, đặt phím tắt riêng, và xem trước khi lấy cấu hình từ GlazeWM. Thanh cũng hiện được không gian làm việc của GlazeWM đang chạy. Mặc định tắt.
- Stage (thử nghiệm) nhóm ứng dụng theo không gian làm việc và hiện cửa sổ đang chờ dưới dạng thẻ xem trước trực tiếp ở mép trái hoặc phải màn hình.

#### Pill

<img src="docs/media/pill.webp" width="100%" alt="Tin nhắn, âm lượng, tai nghe, tải xuống, agent và phiên tập trung trên pill">

<img src="docs/media/pages.webp" width="100%" alt="Mở hẹn giờ, kệ file, bố cục, việc cần làm và thời gian code từ bảng">

- Phần ở giữa thanh. Pill hiện giờ, nhạc, hẹn giờ, tải xuống, agent đang chờ bạn, thay đổi âm lượng hoặc độ sáng, Caps Lock, Num Lock và thông báo mới.
- Bấm chuột phải vào pill để tạm ẩn. Rê chuột đến mép màn hình để hiện lại.
- Rê chuột hoặc bấm để mở bảng. Lăn chuột, kéo, dùng phím mũi tên hoặc dấu chấm để sang trang.
- Tự sắp trang: thêm, đổi tên, xoá trang, kéo ô giữa các trang, chọn trong mọi tiện ích và plugin.
- Thả file vào pill để cất lên kệ.
- Xem ai đang ở phòng thoại Discord cùng bạn và ai đang nói. Tiện ích **Discord** trên thanh hiện avatar; rê vào để tắt mic, chỉnh âm lượng hoặc rời phòng. Kéo ra khỏi thanh thì thành bong bóng bám cạnh trái hoặc phải màn hình, mỗi người một avatar, ai đang nói có viền xanh; kéo về thanh hoặc bấm **Đưa về thanh** trong bảng điều khiển; game exclusive fullscreen vẫn che được cửa sổ nổi. [Thoại Discord](docs/discord-voice.md) đang thử nghiệm. Chỉ chủ ứng dụng và người thử nghiệm được mời mới có thể đăng nhập nếu Discord cấp quyền RPC. Điều khiển cần quyền riêng.
- Thêm ứng dụng đang mở trong Cài đặt > Pill > Sắp xếp ô > + Ứng dụng. Chọn cửa sổ trên trang đó hoặc kéo vào bảng đang mở. Bấm Trả về desktop để hoàn tác.
- Gõ “khám răng 15:00” để thêm sự kiện, gõ câu khác để thêm việc cần làm.

#### Nhạc và lời bài hát

<img src="docs/media/lyrics.webp" width="100%" alt="Lời bài hát sáng từng chữ trên bìa động">

<img src="docs/media/music.webp" width="100%" alt="Nhạc trong bảng chính, màu theo bìa">

- Bìa, tên bài, tiến độ và nút điều khiển cho mọi app báo nhạc với Windows, kể cả trình duyệt.
- Trong **Nhạc và lời bài hát**, bật **Bỏ qua video xem trước trong trình duyệt** để ẩn video im lặng khi tiêu đề không khớp với thẻ đang mở. Các thẻ khác có thể dùng chung phiên âm thanh.
- Pill lấy màu theo bìa, kèm sóng nhạc chuyển động.
- Lời đồng bộ từ Better Lyrics, dự phòng bằng LRCLIB, sáng từng chữ, trên pill hoặc cả trang. Bài chỉ có giờ theo dòng thì giờ từng chữ là ước lượng.
- Khi bật lời bài hát, Pilune gửi tên bài, nghệ sĩ, album và thời lượng đến [Better Lyrics](https://docs.betterlyrics.org/) để tra trong bộ nhớ đệm. Nếu thiếu mốc từng từ hoặc cần đối chiếu xem có đúng bài không, Pilune gửi tên bài, nghệ sĩ và thời lượng đến LRCLIB. Pilune lưu thông tin bài hát và lời nếu có trong các tệp JSON không mã hóa tại `%LOCALAPPDATA%\Pilune\lyrics` (tối đa 32 MiB). Sau bảy ngày, Pilune ngừng dùng lời đã lưu. Kết quả trống chỉ được dùng trong 15 phút. Tệp vẫn còn cho đến khi bị ghi đè hoặc xóa.
- Kéo để cuộn lời, theo lại bài hát, chép một dòng hoặc cả bài.
- Lời chạy sớm hoặc muộn? Bấm chuột phải vào câu đang hát rồi chọn **Khớp lúc này**. Pilune nhớ độ lệch cho đúng bản thu đó.
- Hẹn giờ tắt nhạc sau 15, 30, 60 phút hoặc khi hết bài, bằng nút đồng hồ ở trang lời bài hát hoặc gõ “tắt nhạc sau 30 phút” trong Start.
- Hiện chữ gốc, phiên âm hoặc cả hai. Lời tiếng Trung và tiếng Hàn chưa có phiên âm được phiên âm ngay trên máy, bằng thư viện có sẵn của Windows.
- Có thể bật bìa động của Apple Music, ba mức chất lượng, lưu sẵn trên máy.
- Có thể bật hình trực tiếp của cửa sổ đang phát video ngay trong ô nhạc. Không ghi lại và không gửi đi đâu.
- Cài thêm [tiện ích YouTube](tools/youtube/README.md) cho Chrome và Edge thì ô nhạc chỉ hiện đúng video, kể cả khi thẻ bị che, và lời chạy khớp với video.
- Nhạc đang phát vẫn giữ chỗ trên pill khi có video chạy ở nơi khác.

#### Thông báo

<img src="docs/media/notifications.webp" width="100%" alt="Trả lời tin nhắn ngay từ pill">

- Thông báo của Windows hiện trên pill. Bảng ở góc màn hình được ẩn khi Pilune chạy và trả lại khi Pilune tắt.
- Mở thông báo để trả lời, chọn mục hoặc bấm nút của chính app đó. Cuộc gọi, báo thức và lời nhắc ở lại tới khi bạn xử lý.
- Danh sách thông báo gần đây, bỏ từng cái, xoá hết, chặn app, đặt thời gian hiện từ 3 tới 15 giây. Bấm giữ một thông báo để chọn nhiều cái, rồi đánh dấu đã đọc hoặc xoá.
- Giữ thông báo khi có app toàn màn hình, thoát ra thì pill tóm tắt một lần. Mặc định tắt.
- Bật chế độ yên lặng trong một giờ, tới tối nay, tới sáng mai hoặc tới khi bạn tắt. Trong lúc đó chuông trên thanh có gạch chéo.
- Chế độ yên lặng, và tiện ích Tin nhắn cho Zalo, Messenger, WhatsApp, Telegram cùng các app chat khác, kèm số tin chưa đọc.

#### Start

Chọn **Gỡ cài đặt** trong Start để mở trình gỡ cài đặt của ứng dụng hoặc Steam. Gói từ Store cần được xác nhận trước khi gỡ. Nếu không xác định được ứng dụng, Windows sẽ mở danh sách ứng dụng đã cài đặt.

Trong **Cài đặt → Start và tìm kiếm**, chọn **Mở Start từ nút trên thanh** để giữ nguyên vị trí các biểu tượng.

<img src="docs/media/start.webp" width="100%" alt="Tìm kiếm, tính toán và thêm sự kiện trong Start">

- Mở bằng phím Windows, gõ được ngay. Tìm app, dự án, file, game Steam, cài đặt Windows, cài đặt Pilune và tiện ích. Không cần gõ dấu.
- Trang đầu có app đã ghim, dự án kèm trạng thái Git và file gần đây. Thả app đã ghim này lên app kia để gộp thành thư mục.
- Danh sách mọi app mở bằng nút hoặc ở cuối trang, xem dạng danh sách hoặc lưới, nhảy được theo chữ cái.
- Kéo mép để đổi cỡ Start. Mỗi màn hình nhớ một cỡ riêng.
- Nhấn phím cách hoặc F3 trên một file để xem trước.
- Phần chi tiết cạnh kết quả có sẵn việc cần làm: chạy quyền quản trị, mở vị trí file, ghim, ẩn, gỡ cài đặt, mở bằng VS Code, T3 Code hoặc terminal.
- Gõ để làm luôn:
  - phép tính và đổi đơn vị, như “5 mile sang km”
  - “tắt máy sau 30 phút” hoặc “ngủ lúc 23:30”, pill đếm ngược và huỷ được
  - hẹn giờ hoặc phiên tập trung, bằng số phút
  - cổng trên máy, để mở trong trình duyệt
  - âm lượng, độ sáng, Wi-Fi, Bluetooth, chế độ tối, ánh đêm, chế độ yên lặng và chế độ máy bay
  - sự kiện lịch hoặc việc cần làm
  - `!g`, `!b`, `!ddg`, `!cc`, `!q`, `!k` hoặc tiền tố của bạn để tìm trên web
  - câu hỏi cho AI
- Ngủ, khởi động lại và tắt máy, bấm lần hai để xác nhận. Có thêm nút Ngủ đông khi Windows đã bật tính năng này.
- Giữ Shift khi xác nhận khởi động lại để mở các tùy chọn khôi phục của Windows.
- Mở ổ USB từ Trung tâm điều khiển hoặc bấm **Tháo** và đợi thông báo trước khi rút ổ.
- Bấm phải vào tên bạn hoặc vào Cài đặt → Start để dùng ảnh tài khoản Windows, chọn ảnh trên máy hoặc hiện chữ cái đầu.
- Chọn ảnh của bạn làm nền cho Start, và hiện thẻ Liên kết Điện thoại với tiêu đề các thông báo điện thoại mới nhất. Cả hai mặc định tắt.

#### Alt+Tab và bố cục cửa sổ

<img src="docs/media/switcher.webp" width="100%" alt="Chuyển cửa sổ và gõ để lọc">

- Ba kiểu: ảnh xem trước, biểu tượng hoặc danh sách. Chỉnh được cỡ, độ mờ nền, tiêu đề và gợi ý phím. Cửa sổ đang thu nhỏ hiện hình lần cuối của nó.
- Gõ để lọc, bấm 1–9 để nhảy, Delete để đóng.
- Bấm nhanh thì chuyển thẳng, không vẽ bảng. Độ trễ chỉnh được.
- Có thể giữ bảng mở sau khi thả Alt, rồi chọn bằng phím mũi tên, Enter hoặc bấm chuột.
- Hiện cửa sổ của mọi màn hình hoặc chỉ màn hình có chuột.
- Xếp cửa sổ thành hai cột, ba cột, một lớn hai nhỏ hoặc lưới. Lưu vị trí với một cái tên rồi mở lại.

#### Control Center

Trong **Cài đặt → Thông báo và tập trung → Tập trung và thời gian dùng → Chế độ**, chọn mẫu Làm việc, Chơi game, Ban đêm hoặc tự tạo. Bạn có thể đặt chế độ yên lặng, nền tối cho ứng dụng, nguồn, âm thanh, giữ máy thức, bố cục cửa sổ, tự ẩn thanh và các app cần mở. Mục nào không cần đổi thì giữ nguyên. Chọn chế độ trong Trung tâm điều khiển, tìm tên trong Start hoặc ghi phím tắt. Chọn lại để tắt. Bạn cũng có thể hẹn giờ bật và tắt theo ngày trong tuần. Pilune khôi phục các mục bạn chưa tự đổi và để các app đã mở tiếp tục chạy.

<img src="docs/media/control.webp" width="100%" alt="Âm lượng, Wi-Fi, Bluetooth, âm thanh và màn hình">

- **Wi-Fi:** quét, kết nối, ngắt, xem hoặc chép mật khẩu, cho điện thoại quét mã QR để vào mạng, cường độ sóng, kênh, tốc độ, địa chỉ IP và MAC.
- **Điểm phát sóng di động:** bật, xem tên mạng, mật khẩu và mã QR. Máy có modem 4G hoặc 5G còn có công tắc dữ liệu di động.
- **Bluetooth:** quét, ghép đôi bằng mã hoặc PIN, kết nối, ngắt, quên thiết bị.
- **Công tắc:** máy bay, yên lặng, ánh sáng đêm, nền tối.
- **Giữ máy thức:** một giờ, tới khi bạn tắt, hoặc tới khi agent làm xong.
- **Màn hình:** nhân đôi, mở rộng hoặc chỉ một màn hình. Độ sáng từng màn hình, kể cả màn hình ngoài có hỗ trợ, hoặc một thanh kéo cho tất cả. Đổi tần số quét mà không xác nhận thì tự trở lại.
- **Âm thanh:** loa đang dùng, âm lượng từng app, tắt micro và chỉnh độ nhạy. Lưu thiết bị phát, âm lượng và micro theo tên, rồi chọn lại tại đây hoặc tìm tên trong Start. Pilune báo nếu thiếu thiết bị.
- Thanh kéo âm lượng và độ sáng có thể hiện phần trăm.
- **Nguồn điện:** tiết kiệm, cân bằng, hiệu năng, và mọi gói nguồn của Windows.
- **Pin** của máy và của chuột, bàn phím, tai nghe, tay cầm đang kết nối, như Xbox, DualSense, DualShock 4, Switch Pro và Joy-Con. Thiết bị đang sạc có dấu tia chớp.
- Chụp màn hình, kho tạm, cài đặt, khoá, ngủ và tắt máy.

#### Kho tạm

<img src="docs/media/clipboard.webp" width="100%" alt="Tìm, lọc, xem trước và định dạng thứ vừa chép">

- Win+V mở 30 thứ vừa chép: chữ, mã, lệnh, liên kết, màu, ảnh và file.
- Bấm nút emoji cạnh ô tìm kiếm hoặc gõ `:` trước để tìm emoji. Enter gõ thẳng vào app mà không đổi kho tạm. Ctrl+Enter chỉ chép emoji hoặc mục đang chọn.
- Kéo file đã chép, hoặc ảnh từ danh sách hay phần xem trước, sang ứng dụng khác hay thư mục. Ảnh ra dưới dạng PNG đúng kích thước gốc. Ảnh chụp vừa chép bay về pill, bạn có thể kéo ngay từ đó hoặc từ lịch sử ảnh chụp của Pilune.
- Tìm, lọc theo loại, xem trước bằng phím cách, dán bằng phím 1–9. Ctrl+bấm hoặc Shift+bấm để chọn nhiều mục rồi xoá hoặc kéo ra cùng lúc. Tối đa 50 mục chữ đã ghim được lưu có mã hoá.
- Hiện mã QR của chữ hoặc liên kết đã chép để mở trên điện thoại.
- Sửa chữ trước khi dán: định dạng hoặc thu gọn JSON, Base64, mã hoá URL, bỏ khoảng trắng thừa, đổi hoa thường, sắp dòng, bỏ dòng trùng.

#### Chụp màn hình và ảnh

<img src="docs/media/screenshots.webp" width="100%" alt="Chọn một vùng rồi vẽ lên">

- Bấm Win+Shift+S hoặc Print Screen. Kéo một vùng, bấm một cửa sổ hoặc chụp cả màn hình.
- Đổi phím tắt hoặc trả phím cho Windows trong Cài đặt → Start, cửa sổ và phím → Chụp màn hình. Bạn cũng có thể chụp cả cửa sổ Cài đặt Pilune đang hiện.
- Mũi tên, khung, bút, chữ, số thứ tự, làm mờ ô vuông và bút dạ quang, có hoàn tác và làm lại.
- Lấy chữ trong ảnh bằng OCR của Windows, hoặc chọn từng từ/dòng ngay trên ảnh chụp. Quét mã QR để chép nội dung hoặc mở liên kết `http`/`https` đã kiểm tra. Có thể bật đặt tên file theo nội dung.
- Chụp màn hình HDR vẫn giữ độ sáng tự nhiên.
- **Quay màn hình:** chọn một vùng, một cửa sổ hoặc cả màn hình rồi bấm **Quay**, hoặc bấm Win+Shift+R. Bật tắt tiếng máy, micro và con trỏ tuỳ ý. Pill hiện thời gian, có nút tạm dừng và dừng, quay xong thì kéo thẳng file MP4 từ pill. Quay 30 hoặc 60 khung hình mỗi giây bằng bộ mã hoá video của card đồ hoạ.
- Lịch sử 20 ảnh gần nhất. Thu nhỏ hoặc đổi sang JPEG, PNG, không kèm dữ liệu GPS.

#### File và tải xuống

<img src="docs/media/files.webp" width="100%" alt="Sắp xếp thư mục Tải xuống và theo dõi lượt tải">

- **Kệ file:** thả file vào pill rồi kéo ra sau, từng file hoặc nhiều file cùng lúc. Nhấn phím cách để xem nhanh ảnh, văn bản, PDF và video. Chỉ lưu đường dẫn, file bị đổi tên hay chuyển chỗ vẫn tìm được.
- **Sắp xếp file:** xem file nào đang chờ, chọn xếp theo loại hoặc theo tháng, và đọc ngay file nào sẽ vào đâu. Thêm luật riêng theo loại, tên, tuổi, dung lượng và trang đã tải file về. Xem trước khi chuyển, tự xếp file mới, hoàn tác, và khôi phục nếu lần trước bị ngắt giữa chừng.
- **Tải xuống:** nhiều kết nối cho mỗi file, tạm dừng và nối tiếp. Liên kết magnet và torrent chuyển cho hyperdownload khi app đó đang chạy. Lượt tải của trình duyệt hiện trên pill: tải xong thì bấm để mở, hoặc tìm năm file gần nhất trong Kho tạm.
- Sau khi mở pill, bạn vẫn có thể bấm vào mục Có gì mới và bản cập nhật đã tải. Thông báo đang hiển thị vẫn ở vị trí của pill thu gọn. Lăn chuột trên thông báo để cuộn danh sách tiện ích.
- Mở pill để xem các lượt tải trên trang chính. Có sẵn cả Steam và Epic Games, tắt riêng từng nguồn trong **Cài đặt → Plugin và dịch vụ**. Hai nguồn này chỉ hiện trên pill và cần bật **Báo tải file trên pill**.

### Theo ý bạn

#### Chủ đề và hình nền

<img src="docs/media/themes.webp" width="100%" alt="Màu đổi theo hình nền, rồi tới năm chủ đề">

- Màu theo hình nền, 17 chủ đề có sẵn, hoặc 1.276 chủ đề trong kho, có Catppuccin, Nord, Dracula và Tokyo Night.
- Thanh cũng có thể đổi màu theo app đang dùng.
- Khi Wallpaper Engine là màn hình nền, Pilune lấy màu và ảnh xem trước hình nền theo wallpaper đang chạy trên từng màn hình.
- Chọn giao diện tối, sáng hoặc theo Windows, và Windows có thể tự chuyển tối khi mặt trời lặn hoặc theo giờ bạn đặt. Nền theo hình nền, đậm màu, Mica, Mica tối, Acrylic, kính mờ, kính lỏng hoặc màu đơn. Tự chọn màu nhấn và màu nền, Pilune giữ độ tương phản cho dễ đọc.
- Chỉnh độ bo góc, viền, bóng, khoảng cách mép, chiều cao thanh, cỡ icon, cỡ và độ đậm của chữ, kiểu và tốc độ chuyển động.
- Tìm **Khoảng cách biểu tượng** trong Cài đặt để chỉnh khoảng cách giữa các ứng dụng từ 6 đến 18 px (mặc định 9 px). Thanh cập nhật ngay khi kéo. Với icon 16 px, khoảng cách tối thiểu là 12 px để mỗi nút rộng ít nhất 28 px.
- Lưu chủ đề, hoặc chia sẻ bằng một mã `pilune-1:` ngắn.
- Hình nền riêng cho từng màn hình, từ tranh miễn bản quyền của Bảo tàng Nghệ thuật Cleveland, Wallhaven hoặc thư mục của bạn.

#### Cài đặt

Kéo cạnh hoặc góc để đổi kích thước cửa sổ Cài đặt. Kích thước tối thiểu là 480 × 320 pixel logic.

Mở Pilune lần nữa để vào Cài đặt hoặc quay lại trang đang xem.

<img src="docs/media/settings.webp" width="100%" alt="Đi qua các mục Cài đặt và tìm “hide bar”">

- Trang Tổng quan có hình màn hình thu nhỏ: bấm vào phần nào là tới chỗ chỉnh phần đó. Ô tìm hiểu cả những câu như “ẩn thanh”.
- Mục đã đổi có dấu riêng. Đặt lại một trang rồi hoàn tác được, hoặc đặt lại tất cả sau khi sao lưu.
- Đọc ghi chú phát hành ngay trong app, hoặc chép thông tin máy để báo lỗi. Pilune không tự gửi thông tin này.
- Xuất và nhập file `.pilune`, không kèm địa chỉ thư, đường dẫn riêng hay khoá.
- Có bản mới thì tải ở nền và cài khi Pilune mở lần sau. Tắt được trong Cài đặt → Hệ thống → Cập nhật và giới thiệu.
- Trình đọc màn hình đọc được Pilune và bấm được các nút, và có thể dùng thanh bằng bàn phím.
- Tiếng Việt, tiếng Anh, Tây Ban Nha, Bồ Đào Nha (Brazil), Pháp, Đức, Ý, Ba Lan, Nga, Thổ Nhĩ Kỳ, Indonesia, Nhật, Hàn, Trung giản thể và Trung phồn thể. Phần lớn là bản dịch đầu: [góp ý sửa câu chữ](CONTRIBUTING.md#add-a-language) đều được hoan nghênh.

### Thời gian và kế hoạch

#### Tập trung và thời gian

<img src="docs/media/focus.webp" width="100%" alt="Bắt đầu một phiên tập trung">

- Tập trung 15, 25, 50 phút hoặc số phút tuỳ ý, gắn với một việc. Có thể bật nghỉ 5 phút, hoặc 15 phút sau bốn phiên.
- Thu nhỏ app và trang web trong danh sách của bạn khi phiên đang chạy. Cho dùng lại năm phút ngay từ pill. Biểu đồ bảy ngày.
- Đặt giới hạn mỗi ngày cho từng ứng dụng trong thẻ Thời gian dùng máy hoặc cài đặt. Pill nhắc trước 5 phút và khi hết giờ, cho thêm 15 phút hoặc bỏ giới hạn hôm nay. Ứng dụng vẫn mở.
- Hẹn giờ, bấm giờ có vòng, đếm ngược tới một ngày, giờ thế giới, nhắc nghỉ mắt, thời gian dùng máy, và ngày, tháng, năm đã qua bao nhiêu.
- **Âm thanh nền:** mưa, sóng biển, gió và ồn nâu, hồng, trắng, có âm lượng riêng. Tự tắt sau 15 đến 60 phút hoặc cùng phiên tập trung. Pilune tự tạo âm thanh ngay trên máy.
- **Nhắc lời:** kịch bản cuộn dưới webcam, chỉnh tốc độ, có thể dừng khi bạn ngừng nói và ẩn khi chia sẻ màn hình.

#### Lịch, thư và gói đăng ký

<img src="docs/media/planning.webp" width="100%" alt="Lịch, thư, gói đăng ký, việc cần làm và ghi chú">

- [Plugin CalDAV](docs/plugins.md#caldav-in-the-calendar) đồng bộ sự kiện vào lịch này qua HTTPS. Chọn lịch cần đọc trong plugin hoặc mục **Lịch và nhắc hẹn**. Trong Lịch, Hôm nay và lời nhắc trên pill, bấm vào sự kiện có dấu mũi tên để mở hoặc thu gọn mô tả, địa điểm và liên kết họp. Nút Tham gia vẫn hoạt động riêng.
- **Lịch** từ Google, Outlook hoặc bất kỳ liên kết ICS nào; có thể hiện ngày âm lịch Việt Nam khi dùng dương lịch. Hai lần nhắc và nút Tham gia cho cuộc họp trực tuyến.
- **Hệ lịch:** vào Cài đặt → Lịch và nhắc hẹn → Hệ lịch để chọn **Dương lịch** (mặc định), **Jalali** (lịch Ba Tư theo mặt trời) hoặc **Hijri** (lịch Hồi giáo Umm al-Qura). Lưới tháng, ô **Hôm nay** và ngày trên thanh đều theo lựa chọn này. Bật **Kèm dương lịch** để thấy cả hai: tháng theo dương lịch, ngày của lịch kia nằm bên dưới.
- **Dải tuần của ô Hôm nay:** khi hiện cả hai lịch, mỗi cột trong bảy ngày hiển thị ngày dương lịch trong vòng tròn và ngày của lịch kia bên dưới. Ví dụ, ngày 30 tháng 12 năm 2026 hiển thị `30` phía trên, phía dưới là `9` với Jalali hoặc `21` với Hijri. Ngày đầu tháng của lịch kia còn kèm số tháng, chẳng hạn `1/11`. Bấm một ngày để xem sự kiện của đúng ngày đó.
- **Pill ngày và ngày trên thanh:** ở đây cũng hiện cả hai ngày, ví dụ `Wed, Dec 30 / Dey 09` khi giao diện dùng tiếng Anh. Thanh dọc dùng hai dòng ngày ngắn gọn. Tiện ích **Lịch** và ô **Hôm nay** dùng cùng hệ lịch; để hiện tiện ích trên thanh, vào Cài đặt → Tiện ích → Lịch → Hiện trên thanh. Thời điểm sự kiện và lời nhắc không thay đổi. Cấu hình cũ `jalali = true` chọn chế độ Jalali nếu chưa có `mode`; khi có `mode`, giá trị đó được ưu tiên.
- **Ngày bắt đầu tuần:** trong Cài đặt → Lịch và nhắc hẹn → Ngày bắt đầu tuần, chọn **Thứ Hai**, **Chủ nhật**, hoặc **Thứ Bảy**. Lưới tháng, dải tuần của ô Hôm nay và biểu đồ bảy ngày dùng cùng lựa chọn này. Bản cài mới lấy ngày theo vùng của Windows.
- **Thư:** số thư chưa đọc, người gửi và tiêu đề của nhiều tài khoản. Có thể tự nhập máy chủ IMAP, cổng, kiểu bảo mật (TLS, STARTTLS hoặc không mã hoá trên mạng riêng) và tên đăng nhập, hoặc dùng mật khẩu ứng dụng và tự tìm máy chủ (mặc định TLS). Đăng nhập Google và Microsoft qua trình duyệt cần [đăng ký ứng dụng](docs/mail-sign-in.md).
- **Gói đăng ký:** nhắc gia hạn và hết hạn dùng thử, tổng tháng và năm theo từng loại tiền.
- **Việc cần làm** tự xuống dòng khi nội dung dài. Có thể ghim một việc hoặc cả danh sách lên trên các cửa sổ khác rồi kéo bảng sang màn hình khác.

### Chăm sóc máy

#### Trình quản lý tác vụ

<img src="docs/media/taskmgr.webp" width="100%" alt="Tiến trình, hiệu năng, lịch sử, kết nối và khởi động">

- Có thể mở bằng Ctrl+Shift+Esc thay cho bản của Windows.
- **Tiến trình:** xem theo nhóm, theo cây hoặc phẳng. Tìm theo tên, PID, đường dẫn hoặc `:cổng`. Có chữ ký số, dòng lệnh, tiến trình cha, luồng, cổng đang mở, độ ưu tiên và chế độ tiết kiệm. Kết thúc một, nhiều hoặc cả cây, và từ chối kết thúc tiến trình mà Windows cần.
- Cảnh báo khi một tiến trình cứ mở thêm handle.
- **Hiệu năng:** CPU có phân biệt nhân mạnh và nhân tiết kiệm, bộ nhớ, ổ đĩa, mạng và GPU.
- **Lịch sử:** tối đa 30 ngày, đánh dấu lúc ngủ và tắt máy. Bấm một điểm để xem năm app dùng nhiều nhất.
- **Kết nối:** TCP và UDP, kèm tiến trình đứng sau.
- **Đo tốc độ mạng:** tải xuống, tải lên và độ trễ ngay trong thẻ Mạng, kèm các lần đo gần nhất. Dùng speed.cloudflare.com và chỉ chạy khi bạn bấm nút.
- **Nhắc rút sạc:** pill nhắc rút sạc khi pin đạt 80, 90 hoặc 100%. Chọn mức trong thẻ Pin.
- **Khởi động:** bật, tắt, xoá mục, và dọn các mục đã mất file.

#### Dọn máy

<img src="docs/media/cleanup.webp" width="100%" alt="Quét, chọn và dọn">

- Quét file tạm, ảnh thu nhỏ, bộ đệm shader, báo cáo lỗi, bộ đệm trình duyệt và app, thùng rác, bản cập nhật Windows cũ.
- Tìm bộ đệm của npm, pnpm, Yarn, Bun, pip, uv, Cargo, Go, Gradle, và thư mục build của dự án lâu không đụng tới.
- Cho biết dung lượng trống, file lớn, file tạm và thùng rác của từng ổ đĩa cố định.
- Nói rõ từng nhóm là an toàn, phải tải lại hay mất hẳn. Không xoá gì trước khi bạn bấm hai lần.
- **Dọn RAM:** chọn từng vùng, hoặc tự dọn khi quá 90 %. Lần tự dọn bỏ qua các vùng có thể gây khựng.

### Công cụ khác

#### Hỏi AI

<img src="docs/media/chat.webp" width="100%" alt="Đặt câu hỏi và đọc câu trả lời">

- Alt+C mở khung trò chuyện dùng Claude Code, Codex, Antigravity, Cursor, Command Code hoặc khoá API của bạn. Mỗi công cụ nhớ một model riêng.
- Claude Code có thể đọc tệp, dùng web, sửa tệp, chạy lệnh hoặc gọi máy chủ MCP của bạn. Codex có thể tìm trên web và dẫn nguồn. Tất cả đều tắt cho tới khi bạn bật.
- Hiện được Markdown, mã và công thức toán. Nội dung chỉ nằm trong bộ nhớ và mất khi thoát Pilune.

#### Terminal

<img src="docs/media/terminal.webp" width="100%" alt="Chạy lệnh trong terminal thả xuống">

- Win+` thả terminal xuống từ thanh. Phiên vẫn chạy khi đã ẩn.
- Tab PowerShell, Command Prompt, Git Bash và WSL. Ctrl+Shift+A mở tab quyền quản trị.
- Tab cho biết lệnh đang chạy, đang chờ hay đã xong.
- Hỏi lại trước khi dán nhiều dòng. Chỉnh được shell, chiều cao và cỡ chữ.

#### Lập trình

<img src="docs/media/coding.webp" width="100%" alt="Git, GitHub, hạn mức AI, máy và cổng dev từ thanh">

<img src="docs/media/agents.webp" width="100%" alt="Agent chờ duyệt, rồi làm xong">

- **Agent:** các agent đang chạy trong T3 Code, agent nào chờ duyệt hoặc chờ trả lời. Pilune báo khi có agent làm xong và mở đúng thread của nó.
- **Hạn mức AI:** hạn mức 5 giờ và theo tuần của Claude, Codex, Antigravity, thêm Cursor và Command Code nếu bạn bật, nhiều tài khoản, kèm giờ đặt lại và dự đoán có đủ dùng hay không. Chỉ cần ứng dụng ChatGPT hoặc Antigravity, không phải cài công cụ dòng lệnh. Ứng dụng Claude cần đăng nhập thêm một lần.
- **Dự án:** nhánh, file chưa commit, commit chưa đẩy. Mở bằng VS Code, T3 Code hoặc terminal.
- **GitHub:** pull request, yêu cầu review, kiểm tra tự động và lưới đóng góp, qua lệnh `gh` bạn đã đăng nhập.
- **Cổng dev và Docker:** cái gì đang nghe ở cổng nào. Mở, dừng, chạy và dừng container.
- **Server:** kiểm tra các địa chỉ của bạn mỗi phút, kèm thời gian phản hồi.
- **Thời gian code** theo trình soạn thảo và theo ngày.
- **Đồ nghề:** JSON, Base64, mã hoá URL, băm, UUID, giờ Unix, hệ cơ số, chữ và JWT.
- **Lấy màu:** HEX, RGB, HSL, OKLCH và độ tương phản, từ bất kỳ đâu trên màn hình.

### Tiện ích và plugin

#### Đủ 60 tiện ích

**Thói quen** cho phép chọn ngày trong tuần, đánh dấu việc đã làm và xem chuỗi ngày duy trì. Trên màn hình nền, chọn Hôm nay, Lưới hoặc Năm. Bấm **Bàn phím cảm ứng** trên thanh để mở bàn phím Windows.

**Lời bài hát** chạy theo nhạc trên màn hình nền. Chọn hai câu, danh sách hoặc chữ trên bìa. Bấm để mở trang lời bài hát.

<img src="docs/media/widgets-time.webp" width="100%" alt="Tiện ích thời gian và thời tiết">

<img src="docs/media/widgets-work.webp" width="100%" alt="Tiện ích công việc và trực tuyến">

<img src="docs/media/widgets-pc.webp" width="100%" alt="Tiện ích máy">

<img src="docs/media/widgets-code.webp" width="100%" alt="Tiện ích lập trình">

Tiện ích đặt được trên thanh, trong pill hoặc trên màn hình nền. Năm mục có dấu * không đặt lên thanh.

**Trên màn hình nền:** đặt tiện ích ngay trên hình nền với cỡ nhỏ, vừa hoặc lớn. Bấm chuột phải vào tiện ích trong bảng, hoặc chọn trong Cài đặt → Thanh → Màn hình nền. Kéo tới đâu tuỳ bạn: tiện ích tự khớp vào lưới, nhớ màn hình của nó và nằm sau các cửa sổ. Kéo tiện ích giữa thanh, pill và màn hình nền hoặc kéo từ mục Thêm tiện ích trong Cài đặt → Thanh → Màn hình nền. Thả lên pill đang đóng để đưa vào trang chính. Nhấn Esc để huỷ. Nếu thích dùng chuột bấm, tắt Kéo tiện ích đến mọi nơi ở cùng trang cài đặt. Chọn mặt riêng cho từng tiện ích như dự báo theo giờ, lịch tháng, đồng hồ kim, vòng pin hoặc mỗi ngày trong năm là một chấm. Thử sáu kiểu ngay trên hình nền, rồi chọn màu nhấn và phông chữ cho từng tiện ích hoặc kiểu chung. Rê chuột để mở trình đơn, kéo để tua nhạc, bấm để hẹn giờ hoặc chuyển tháng.

Tiện ích Ảnh hiện một ảnh trên máy hoặc đổi ảnh trong thư mục mỗi 5 phút, 30 phút, một giờ hay một ngày. Bấm tiện ích để chọn nguồn trong cài đặt Màn hình nền.

Trang trí tất cả như nhau hoặc từng cái một: kính mờ, kính lỏng, acrylic, màu đơn, theo chủ đề hoặc không có nền. Chỉnh màu, độ mờ, độ phủ, màu chữ, bo góc, viền và bóng đổ, xem trước ngay trên hình nền của bạn. Tiện ích nghiêng theo chuột với một vệt sáng dịu.

| Nhóm | Tiện ích |
|---|---|
| Lập trình | Dự án, Hạn mức AI, GitHub, Cổng dev, Server, Thời gian code, Đồ nghề, Lấy màu, Agent* |
| Máy | Máy tính, Mạng, Độ trễ, Dọn máy, Ổ đĩa, Thùng rác, Pin, Pin thiết bị, Máy chạy được, Thời gian dùng máy, Nút nhanh, Bàn phím cảm ứng |
| Thời gian | Gói đăng ký, Đồng hồ, Lịch, Giờ thế giới, Hẹn giờ, Tập trung, Bấm giờ, Đếm ngược, Nghỉ mắt, Ngày tháng năm |
| Thời tiết | Thời tiết, Không khí, Mặt trời, Mặt trăng |
| Công việc | Âm thanh nền, Hình nền, Ứng dụng, Không gian làm việc, Thói quen, Việc cần làm, Nhắc lời, Ghi chú, Kho tạm, Kệ file, Sắp xếp file, Ảnh chụp, Tải xuống, Đổi đơn vị, Mỗi ngày một câu, Lời bài hát, Nhạc đang phát*, Thông báo*, Bố cục*, Ảnh* |
| Trực tuyến | Tỷ giá, Tin tức, Thư, Tin nhắn, Discord |

#### Đủ 54 plugin

[Plugin cục bộ](docs/plugins.md#local-plugins-in-this-build)

- CalDAV đồng bộ lịch bạn chọn.
- Steam hiện tiến độ tải từ nhật ký và tệp trạng thái trên máy.
- Epic Games hiện tiến độ từ hàng đợi và cửa sổ ứng dụng.
- CS2 hiện tỉ số và thông báo trận đấu qua Game State Integration.
- League of Legends hiện tỉ số và đếm ngược hồi sinh từ ứng dụng trên máy.
- RustCord hiện số tin chưa đọc từ thông báo và tiêu đề cửa sổ.

<img src="docs/media/plugins.webp" width="100%" alt="Mọi plugin có sẵn">

| Loại | Plugin |
|---|---|
| Nhà ở | Home Assistant, AdGuard Home |
| Thể thao | Bóng đá, Formula 1 |
| Giải trí | Lịch chiếu cho AniList, Phim bộ, Last.fm, Bluesky, Mastodon |
| Trò chơi | Cờ vua, Giảm giá game |
| Kế hoạch | Todoist, Toggl Track, Ngày nghỉ lễ |
| Học tập | Hacker News, Codeforces, Ngày này năm xưa, Động đất |
| Thanh toán và bán hàng | Stripe, Paddle, Lemon Squeezy, Gumroad, Polar, Dodo Payments, Shopify |
| Trang web và lượt truy cập | Google Analytics, Search Console, Plausible, DataFast, Dub |
| Làm và chạy phần mềm | Vercel, Supabase, Sentry, Linear, Resend, Tình trạng dịch vụ, WakaTime |
| Gói thư viện | npm, crates.io, PyPI |
| Số dư AI | OpenRouter, DeepSeek |
| Người theo dõi | YouTube, X, Instagram |
| Thị trường và luyện tập | Chứng khoán, Tiền số, LeetCode |

Dịch vụ nào hỗ trợ thì có đăng nhập qua trình duyệt, hoặc dùng luôn công cụ dòng lệnh chính thức mà bạn đã đăng nhập. Dịch vụ còn lại dùng khoá, được kiểm tra trước khi lưu. Xem [cách thiết lập từng plugin và cách tự viết](docs/plugins.md) bằng một file TOML.

### Phím tắt, riêng tư và khôi phục

#### Phím tắt

| Phím | Việc |
|---|---|
| Win | Start |
| Win+S, Win+Q | Tìm kiếm |
| Alt+Space | Tìm kiếm, nếu bạn bật |
| Win+A | Control Center |
| Win+N | Thông báo |
| Win+V | Kho tạm |
| Win+B | Khay hệ thống |
| Win+T | Chọn biểu tượng ứng dụng. Dùng phím mũi tên để di chuyển, Enter để mở, Shift+F10 để xem menu và Esc để thoát |
| Win+X | Menu nhanh, có ngủ, ngủ đông, đăng xuất, khởi động lại và tắt máy. Nhấn chữ cái hiện cạnh mục để chọn |
| Win+1…9 | Mở hoặc chuyển tới app. Thêm Shift để mở cửa sổ mới |
| Win+Ctrl+1…9 | Chuyển tới cửa sổ vừa dùng của ứng dụng hoặc nhóm |
| Win+Alt+1…9 | Mở menu ứng dụng hoặc nhóm |
| Win+` | Terminal |
| Alt+Tab | Chuyển cửa sổ |
| Alt+C | Hỏi AI |
| Ctrl+Shift+Esc | Trình quản lý tác vụ |
| Win+Shift+S, Print Screen | Chụp màn hình |
| Win+Shift+R | Quay màn hình |
| Phím âm lượng | Âm lượng trên pill |

Phím nào cũng trả lại cho Windows được trong Cài đặt → Start, cửa sổ và phím → Phím tắt. Có thể chặn riêng phím Windows trong game toàn màn hình.

Trên các icon của thanh:

| Chuột | Việc |
|---|---|
| Bấm | Mở, thu nhỏ hoặc mở lại |
| Shift+bấm | Mở thêm cửa sổ |
| Ctrl+bấm | Lần lượt qua các cửa sổ của app |
| Ctrl+Shift+bấm | Chạy quyền quản trị |
| Bấm chuột giữa | Mở thêm cửa sổ, hoặc đóng cửa sổ vừa dùng nếu bạn chọn vậy trong Cài đặt |
| Thả file lên icon | Mở file bằng app đó, nếu app nhận |

**Cử chỉ touchpad:** vuốt hoặc chạm ba, bốn ngón để chuyển app, đổi âm lượng hay bài hát, sang không gian làm việc khác, hoặc mở Start, Control Center, thông báo, kho tạm và nhiều thứ nữa. Cần bàn di chuột chính xác (Precision Touchpad), mặc định tắt: bật trong Cài đặt → Start, cửa sổ và phím → Phím tắt, rồi chọn Không làm gì cho các cử chỉ trùng trong Windows.

#### Riêng tư và khôi phục

- Không gửi dữ liệu đo đạc, không cần tài khoản Pilune. Cài đặt → Hệ thống → Riêng tư và dữ liệu liệt kê mọi địa chỉ mà cấu hình hiện tại kết nối tới. Chi tiết trong [PRIVACY.md](PRIVACY.md).
- Khoá và mật khẩu nằm trong Windows Credential Manager.
- Trong **Riêng tư và dữ liệu**, ẩn Pilune khi chia sẻ, quay hoặc chụp màn hình bằng ứng dụng tuân theo cài đặt chụp của Windows.
- Quyền quản trị là tuỳ chọn. Một trợ thủ, đồng ý một lần, lo phím tắt trong app quyền cao và dọn RAM sâu hơn. Chi tiết trong [SECURITY.md](SECURITY.md).
- Một tiến trình thứ hai trông chừng thanh. Nếu thanh tắt đột ngột, taskbar Windows hiện lại và Pilune tự mở lại.
- `pilune.exe --restore` trả lại taskbar Windows bất cứ lúc nào.

### Về các ảnh ở đây

Mọi bảng trong ảnh do chính bộ vẽ của Pilune vẽ ra, và một [bài thử](crates/app/tests/readme/mod.rs) chạy đúng mã của app để tới từng bảng. Sau đó một đoạn mã ghép các khung thành hình động, thêm màn hình phía sau, con trỏ, gợi ý phím và chuyển cảnh, nên đây không phải video quay màn hình. Phim ở đầu trang cũng dựng như vậy, nhạc nền được viết bằng mã riêng cho dự án. Bài hát trong phim là bài tự đặt ra, bìa nhạc và hình nền là tranh thuộc phạm vi công cộng, số liệu là số mẫu. Hình bên trong ô xem trước cửa sổ là hình minh hoạ. Thời tiết, không khí, giờ mặt trời, tỷ giá, tin tức, npm, crates.io, PyPI, tiền số và tình trạng dịch vụ là số thật, công khai, lấy cuối tháng 12/2026, với địa điểm là London. Phần nào có thể là chuyện riêng thì dùng dữ liệu mẫu: thông báo, thư, dự án, tiến trình, mạng và số liệu kinh doanh.

Bài hát là thật: *Blinding Lights* của The Weeknd và *Kill Bill* của SZA, bìa lấy từ kho iTunes. Bìa thuộc về chủ sở hữu, chỉ dùng để minh hoạ trình phát nhạc. Lời lấy từ LRCLIB. Lời có bản quyền nên trong ảnh chỉ để rõ câu đang hát, các câu khác được làm mờ. Trong app thì hiện đủ. Bìa động là bản Apple Music cung cấp cho album này.

## Tải và cài

Pilune hỗ trợ chính thức Windows 11 (x64). Tải `Pilune-Setup.exe` ở [Releases](https://github.com/JunnDung/pilune/releases) hoặc [tự dựng](#dựng-từ-mã-nguồn). Bộ cài chỉ cài cho người dùng hiện tại, không cần quyền quản trị, cho chọn ngôn ngữ và thư mục, hiện ngay khi bạn đăng nhập Windows và tự cập nhật từ GitHub Releases. Bộ cài chưa có chữ ký số nên SmartScreen có thể cảnh báo. Hãy so mã SHA-256 trên trang phát hành trước khi chạy. Xem [chính sách ký mã](docs/code-signing.md).

**Windows 10 22H2 (x64, build 19045) đang được thử nghiệm.** Pilune dùng nền đặc thay cho kính mờ và mở Cài đặt Windows khi bạn chọn Yên lặng hoặc Ánh sáng đêm. Một số trang chỉ có trên Windows 11 được ẩn khỏi tìm kiếm. Chưa xác nhận hoạt động của bộ cài, khay hệ thống và khả năng khôi phục taskbar trên máy Windows 10 thật.

**Muốn lấy lại taskbar Windows**, chạy lệnh này trong PowerShell, hoặc gỡ Pilune trong Cài đặt Windows → Ứng dụng:

```powershell
& "$env:LOCALAPPDATA\Programs\Pilune\pilune.exe" --restore
```

Pilune không gửi dữ liệu đo đạc. [PRIVACY.md](PRIVACY.md) liệt kê mọi kết nối của từng tính năng, [SECURITY.md](SECURITY.md) giải thích trợ thủ quyền quản trị tuỳ chọn.

## Dựng từ mã nguồn

Cài Rust stable (MSVC), Visual Studio Build Tools với *Desktop development with C++* và Windows SDK, rồi chạy:

```powershell
git clone https://github.com/JunnDung/pilune
cd pilune
cargo build --locked --release -p pilune -p pilune-clean
.\target\release\pilune.exe            # mở
.\target\release\pilune.exe --restore  # tắt và trả lại taskbar
```

`.\tools\package.ps1` dựng bộ cài.

## Đóng góp

Lúc này, báo lỗi từ máy khác là giúp nhiều nhất, nhất là máy có màn hình lạ, tỉ lệ phóng khác, laptop hoặc bản Windows khác. Muốn viết mã thì chọn một [việc dễ bắt đầu](https://github.com/JunnDung/pilune/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22), đọc [CONTRIBUTING.md](CONTRIBUTING.md) và [cấu trúc dự án](docs/architecture.md). Viết tiếng Việt hay tiếng Anh đều được.

### Sắp tới

- Thử trên nhiều máy, màn hình và bản Windows hơn
- Bộ cài có chữ ký số
- Hình nền động
- Mỗi bản dùng ít bộ nhớ và CPU hơn

Việc đang mở nằm trong [issues](https://github.com/JunnDung/pilune/issues). Thay đổi của từng bản nằm trong [changelog](CHANGELOG.md).

## Giấy phép và ghi công

Pilune phát hành theo giấy phép [GPL-3.0](LICENSE). Mã riêng của Pilune là GPL-3.0-or-later, còn các tệp dựa trên [GlazeWM](https://github.com/glzr-io/glazewm) và [Smooth](https://github.com/fursonek/Smooth) là GPL-3.0-only. Xem [giấy phép bên thứ ba](THIRD-PARTY-NOTICES.md) và [nguồn hình](docs/mockup/assets/LICENSES.md). Tranh nền là *View of Schroon Mountain* của Thomas Cole (1838), Bảo tàng Nghệ thuật Cleveland, CC0. Tên và logo sản phẩm thuộc về chủ sở hữu, chỉ dùng để nhận biết, không hàm ý hợp tác hay chứng thực.

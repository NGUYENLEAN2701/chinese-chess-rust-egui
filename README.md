# Cờ tướng (Rust + egui)

Game cờ tướng viết bằng Rust và egui/eframe: hai người chơi trên cùng một máy, hoặc đánh với engine PikaRust (bản Pikafish viết lại bằng Rust) hay Pikafish.

## Tải và cài (không cần build)

Bản cài sẵn cho Linux 64-bit (amd64): **Debian 13+, Ubuntu 24.04+, Linux Mint 22+** nằm trong [`goi-cai-linux/`](goi-cai-linux/).

```bash
sudo apt install ./co-tuong_0.3.1_amd64.deb
```

## Chạy

```bash
cargo run --release
cargo test --release   # kiểm tra luật (gồm perft độ sâu 3 = 79666)
cargo test --release -- --ignored   # thử kết nối engine thật
```

## Tính năng

- Luật đầy đủ: cung tướng, sĩ, tượng không qua sông và bị cản mắt, mã bị cản chân,
  pháo ăn qua ngòi, tốt qua sông được đi ngang, luật hai tướng không được đối mặt.
- Chỉ cho đi nước hợp lệ (không được để tướng mình bị chiếu), báo chiếu tướng, chiếu bí / hết nước là thua.
- Gợi ý nước đi khi chọn quân, đánh dấu nước vừa đi.
- Nhật ký nước đi theo ký hiệu quốc tế: `C2=5`, `n8+7`, `R1-1`.
  - Quân: K tướng, A sĩ, B tượng, R xe, C pháo, N mã, P chốt; bên Đỏ viết hoa, bên Đen viết thường
    (chữ trên quân cờ khi tắt chữ Hán cũng dùng các ký hiệu này).
  - Hướng: `+` tiến, `-` lui, `=` ngang. Cột đánh số 1..9 từ phải sang trái theo góc nhìn bên đi.
  - Hai quân cùng loại trên một cột: `+` quân phía trước, `-` quân phía sau, đứng trước tên quân (`+n+6`, `-R=3`).
  - 3 đến 5 chốt trên một cột: con đầu `+`, con cuối `-`, ở giữa đánh số 2..4 (`2p=2`). Nếu cột khác cũng có quân mang
    cùng dấu thì ghi thêm cột xuất phát sau tên quân (`+p1+1`, `-p9=8`).
  - Ký hiệu sau nước đi: `*` ăn quân, `'` chiếu, `"` chiếu bí (chiếu hết, hoặc làm bên kia hết đường đi);
    ghép lại `*'` ăn quân và chiếu, `*"` ăn quân và chiếu bí
    (ví dụ `C2+7*`, `R1+9'`, `C5+4*'`).
- Đi lại (Ctrl+Z), ván mới (N), xoay bàn cờ (F), lưu (Ctrl+S), mở (Ctrl+O).
- Luật lặp lại thế cờ (mọi chế độ chơi): thế cờ hiện tại (vị trí quân và bên đi) xuất hiện lần thứ 3 trong ván (không
  cần liên tục) thì có **cảnh báo** (dòng màu cam dưới dòng trạng thái, cho biết lặp thêm lần nữa sẽ hoà hay bên nào bị xử
  thua). Xuất hiện lần thứ 4 thì **xử**, xét các nước đi từ lần xuất hiện đầu tiên tới giờ:
  - **Trường chiếu**: một bên nước nào cũng chiếu (bằng một hay nhiều quân) thì bên đó bị xử thua.
  - **Trường tróc**: một bên nước nào cũng chiếu hoặc đuổi (có ít nhất một nước đuổi) thì bên đó bị xử thua. "Đuổi" là nước
    tạo ra mối đe doạ mới ăn một quân đối phương (không phải tướng) mà quân đó không có quân canh giữ (ăn xong đối phương
    không ăn lại được). Theo luật quốc tế, tướng và chốt đuổi quân thì không tính.
  - Một bên trường chiếu, bên kia trường tróc: bên trường chiếu thua. Cả hai cùng vi phạm một loại, hoặc không ai vi phạm: **hoà**.
  - Chiếu / đuổi liên tục mà thế cờ không lặp lại thì không bị xử gì.
  Dòng trạng thái ghi rõ, ví dụ "Đen thắng! (Đỏ phạm luật trường chiếu)" hoặc "Hoà! (thế cờ lặp lại 4 lần)".
- Máy đấu máy: thêm luật **hoà** khi đi 40 nước liền (mỗi bên 40 lượt) không có quân nào bị ăn. Ván máy đấu máy kết thúc (hoà hoặc chiếu bí) thì app chuyển về chế độ 2 người; nếu biên bản chưa có
  kết quả thì kết quả được ghi vào.
- Chấm tròn đỏ ở góc phải bàn cờ chỉ phía quân Đỏ (góc dưới khi quân Đỏ ở dưới, góc trên khi đã xoay bàn cờ).
- Khi xếp cờ có nút "🔄 Xoay bàn cờ" (hoặc phím F) để xếp theo chiều nhìn của bên Đen.
- Nhật ký nước đi nằm trong khung riêng giữa bàn cờ và khung chức năng (kéo mép để chỉnh độ rộng), chữ to hơn 2 cỡ.
- Nhật ký nước đi dạng cây:
  - Dòng đầu là FEN thế xuất phát của ván (bấm để về đầu ván, chuột phải để chép FEN).
  - Bấm vào một nước (hoặc dùng ◀ ▶ ⏮ ⏭, phím ←/→/Home/End) để xem lại thế cờ sau nước đó.
  - Đang xem lại mà đi một nước khác thì tạo **nhánh mới**; nhánh cũ vẫn giữ. Đi đúng nước đã có thì chỉ đi
    theo nhánh cũ.
  - Nhánh phụ nằm ngay dưới dòng có nước mà nó thay thế, thụt vào và ghi 2 nước một dòng như nhánh chính; nhánh phụ trong
    nhánh phụ thì thụt tiếp, có vạch dọc cho từng cấp. Lồng sâu quá bề rộng khung thì kéo rộng khung hoặc cuộn ngang.
  - Nút "▼ 2 nhánh thay C2=5" ở mỗi chỗ rẽ để ẩn / hiện các nhánh ở đó; nút **Ẩn / Hiện nhánh phụ** (cạnh Biên bản) cho tất
    cả. Chuyển tới một nước nằm trong nhánh đang ẩn thì nhánh đó tự hiện ra.
  - Khi đang xem lại giữa ván, máy không tự đi (để khỏi tạo nhánh ngoài ý muốn); bấm "Cho máy đi từ đây" nếu muốn.
  - Chuột phải vào một nước: đưa nhánh đó lên nhánh chính, hoặc xoá từ nước đó trở đi.
- **📝 Biên bản** (trong nhật ký, trên nút Chấm điểm): điền ngày giờ thi đấu (nút "Bây giờ" điền giờ máy; mở lần đầu
  tự điền sẵn), giải đấu, vòng, địa điểm, tên bên Đỏ / bên Đen, kết quả, ghi chú nhiều dòng. Dòng tóm tắt hiện ngay dưới nút.
  Biên bản được lưu ở đầu file `.cotuong` (các dòng `Date:`, `Time:`, `Event:`, `Round:`, `Site:`, `Red:`, `Black:`,
  `Result:` (1-0 / 1/2-1/2 / 0-1), `Note:`) và đọc lại khi mở file; file cũ không có biên bản vẫn mở được.
  Lưu lần đầu thì tên file gợi ý là "Tên Đỏ - Tên Đen.cotuong". Ván mới / mở ván khác thì biên bản được làm trống.
- **⚖ Chấm điểm** (trong nhật ký): engine đánh giá thế cờ sau từng nước, cả nhánh chính lẫn các nhánh phụ,
  ở độ sâu chọn được (mặc định 10). Điểm hiện ngay sau mỗi nước (theo bên Đỏ), thế xuất phát có điểm riêng
  dưới dòng FEN. Nước làm bên đi mất điểm được đánh dấu: `?!` đáng ngờ (≥ 0.6), `?` sai (≥ 1.2), `??` hỏng nặng (≥ 3);
  rê chuột lên để xem mất bao nhiêu. Bấm lại "Chấm điểm" sau khi đi thêm nước/nhánh thì chỉ chấm các nước chưa có điểm;
  đổi độ sâu thì chấm lại tất cả. "✕" xoá điểm. Mở ván hoặc ván mới thì điểm cũ bị xoá.
  - "Đi lại" giờ chỉ lùi về nước trước, các nước đã đi vẫn còn trong nhật ký.
  - Lưu (Ctrl+S) ghi nhánh chứa thế đang xem (đi tiếp theo nhánh chính tới cuối); các nhánh khác chưa được lưu vào file.

## Engine (PikaRust / Pikafish)

Chương trình tìm engine theo thứ tự:

1. Biến môi trường `PIKARUST`, rồi `PIKAFISH` (đường dẫn tới file chạy).
2. `pikarust-engine/pikarust` (ưu tiên), cùng file mạng `pikarust-engine/models/pikafish.nnue`.
   PikaRust 0.2.0 cần đúng mạng có SHA-256 `92b5fb5d…59bb2`; file `pikafish.nnue` của Pikafish C++
   là phiên bản khác, đừng dùng lẫn. Có thể đặt `PIKARUST_NNUE_FILE` để chỉ định mạng khác.
3. `pikafish-engine/` (Pikafish C++ dựng sẵn theo hệ điều hành, ví dụ `Pikafish-Linux-x86-64-universal`,
   cùng `pikafish.nnue` để cạnh nó) — dùng khi không có PikaRust (ví dụ trên Windows/macOS).

Hoặc mở mục "Đường dẫn engine" và bấm vào đường dẫn để chọn file engine (hộp thoại mở ngay ở thư mục engine hiện tại); chọn xong là tự kết nối, ván đang chơi vẫn giữ nguyên. Loại engine được nhận diện theo
tên file: tên có chữ `pikarust` thì chạy với `--eval-file`, còn lại coi như Pikafish (`setoption EvalFile`).
Trên Linux/macOS, nếu file engine chưa có quyền thực thi, chương trình tự `chmod +x`.

- Chế độ: hai người, bạn cầm Đỏ / Đen đánh với máy, hoặc máy đấu máy.
- Cấp độ: tick **Độ sâu** và/hoặc **Thời gian** (giây/nước) rồi nhập tham số bên cạnh. Tick cả hai thì máy dừng
  ở giới hạn nào đến trước (`go depth N movetime M`). Luôn phải tick ít nhất một ô. Nút "Mẫu ▾" chọn nhanh các mức
  có sẵn: Dễ (độ sâu 1), Vừa (độ sâu 5), Khó (1 giây/nước), Đại kiện tướng (3 giây/nước). Cấp độ được nhớ giữa các lần mở app.
- Gợi ý nước đi (phím H): hiện mũi tên trên bàn cờ.
- Phân tích: engine suy nghĩ liên tục, hiện điểm đánh giá (theo góc nhìn bên Đỏ) và biến chính.
  PikaRust chỉ in kết quả khi tìm xong, nên với PikaRust app chạy `go depth 1, 2, 3…` nối tiếp
  (tối đa 64) thay cho `go infinite`; điểm và biến chính cập nhật sau mỗi độ sâu.
- Khi đánh với máy, "Đi lại" lùi cả nước của máy để trả lượt về cho bạn.
- Ô **Đánh giá** luôn hiện (dưới nút Duyệt các nước, trên phần thư viện cờ): điểm theo bên Đỏ, độ sâu, thanh ưu thế
  (phần đỏ của Đỏ, phần đen của Đen) và biến chính. Chưa phân tích thì là `Đánh giá (độ sâu 0): +0.00 (Cân)`.
- Ô tick **Ẩn đánh giá khi máy đi**: không hiện điểm, độ sâu, biến chính của các lượt máy tự tính nước (kể cả sau khi
  máy đã đi), để người chơi không biết máy định đi gì. Phân tích và gợi ý do bạn bấm vẫn hiện. Lựa chọn được nhớ.
- **📖 Kỳ phổ…** (dưới nút Duyệt các nước): cửa sổ soạn / xem kỳ phổ, tức cây các phương án nước đi kèm ghi chú.
  - **Tạo** (từ thế ban đầu hoặc từ thế đang xem), **Mở…**, **Lưu**, **Lưu thành…** file `.kypho`. Có thay đổi chưa lưu
    thì báo, và hỏi lại trước khi tạo / mở kỳ phổ khác.
  - **Tên kỳ phổ** và **Ghi chú** chung (bấm để mở ra).
  - **Nhật ký**: đường đi từ thế xuất phát tới thế đang xem (`Đầu 1. C2=5 ...`); bấm vào một nước để quay lại đó.
  - **Danh sách nước đi**: các phương án đi tiếp ở thế đang xem, mỗi nước hiện **tiêu đề**; bấm vào tiêu đề thì mở ra
    khung rộng với ô tiêu đề ở trên và ô **ghi chú** nhiều dòng ở dưới (bấm lần nữa hoặc "Thu gọn" để đóng; rê chuột lên
    tiêu đề để đọc nhanh ghi chú). Nút ⬆ ⬇ đổi thứ tự, ✕ xoá (cùng các nước sau nó); `›n` cho biết nước đó còn n phương
    án đi tiếp. Bấm một nước thì bàn cờ hiện thế sau nước đó
    và danh sách chuyển sang các nước tiếp theo.
  - **➕ Thêm phương án từ nhật ký**: đánh trên bàn cờ (hai người, đấu với máy hay máy đấu máy) rồi bấm để nhập các nước
    của nhánh đang xem trong nhật ký (từ nước đầu tới cuối nhánh) vào kỳ phổ; nước đã có thì giữ, nước mới thành phương án
    mới. "Tất cả các nhánh" nhập mọi nhánh trong nhật ký. Nếu kỳ phổ soạn từ thế giữa ván thì chỉ nhập phần sau thế đó;
    kỳ phổ còn trống thì lấy luôn thế xuất phát của ván.
  - Bàn cờ: nếu ván trên bàn cùng thế xuất phát với kỳ phổ thì đường đi được thêm vào nhật ký chính thành một nhánh (không
    mất nước đã đi); khác thế xuất phát thì bàn cờ được thay bằng thế của kỳ phổ. Mở kỳ phổ thì app chuyển về chế độ hai
    người; vẫn chọn lại được chế độ đấu với máy / máy đấu máy như thường.
  - File `.kypho` là chữ thường: các dòng `Name:`, `Note:`, `FEN:`, rồi `Moves:` và mỗi nước một dòng dạng UCI, thụt 2 dấu
    cách mỗi cấp, sau nước là ` | tiêu đề | ghi chú` (xuống dòng viết `\n`, gạch đứng `\|`). File cũ chỉ có một phần
    sau nước thì phần đó được coi là tiêu đề.
- **📚 Thư viện cờ (chessdb.cn)** (ô tick, dưới ô Đánh giá): tick thì mới tra thư viện cờ trên mạng; bỏ tick thì app
  không gọi mạng và máy không đi theo thư viện (lựa chọn được nhớ). Khi tick: danh sách các nước của thư viện cờ trên mạng
  [chessdb.cn](https://chessdb.cn/query_en/) cho thế đang xem: điểm (theo bên Đỏ), % thắng của bên đi, ghi chú của
  thư viện, theo đúng thứ tự thư viện trả về; nước đầu tiên (nước máy sẽ đi) tô xanh. Bấm một nước để xem mũi tên, bấm đúp để đi.
  - Hai ô tick **Đỏ** / **Đen**: khi máy cầm bên được tick, máy đi nước đầu tiên trong danh sách thư viện trả về
    (không xét điểm). Thư viện không có thế cờ này hoặc không trả lời được (mất mạng, chờ quá 8 giây) thì engine tự tìm
    như thường. Lựa chọn được nhớ giữa các lần mở app.
  - Dùng API `http://www.chessdb.cn/chessdb.php?action=queryall&board=<FEN>` (cần mạng). Kết quả được nhớ trong lúc
    chạy app nên mỗi thế cờ chỉ hỏi một lần. Đặt `CHESSDB_URL` để dùng địa chỉ khác.
- **📋 Duyệt các nước…**: liệt kê mọi nước hợp lệ của thế cờ hiện tại và chấm điểm từng nước bằng engine
  (`go depth N searchmoves <nước>`):
  1. Lượt 1: mỗi nước ở độ sâu 10.
  2. Lượt 2: mỗi nước ở độ sâu 20, theo thứ tự điểm lượt 1 từ tốt đến kém.
  3. Lượt 3: phân tích tiếp nước tốt nhất (`go infinite searchmoves`), hiện độ sâu, điểm và biến chính, chạy đến khi bấm Dừng.

  Hai độ sâu chỉnh được trước khi bắt đầu. Điểm hiển thị theo bên Đỏ, bảng xếp theo nước tốt nhất cho bên đang đi.
  Bấm một nước để hiện mũi tên trên bàn, bấm đúp để đi nước đó. Có thể Dừng / Tiếp tục; đổi thế cờ thì kết quả cũ
  được giữ và hiện lại khi đi lại về đúng thế đó. Đóng cửa sổ là dừng duyệt.
- **⚙ Cài đặt** (cạnh tiêu đề Engine Pikafish): chỉnh Threads (số luồng CPU) và Hash (16 MB – 8 GB).
  Bấm "Áp dụng" là có hiệu lực ngay (nếu máy đang nghĩ, lượt đó dừng lại rồi chạy tiếp với cấu hình mới).
  Cấu hình được lưu lại cho lần mở app sau.

## Chơi trên Ziga và tự lưu ván

Nút **▶ Chơi trên Ziga** (khung chức năng) mở [zigavn.com](https://zigavn.com/) trong một cửa sổ trình duyệt riêng.

- Hết ván là tự lưu file `.cotuong` vào `~/Documents/Ziga` (đổi được trong "Tuỳ chọn Ziga"), kèm tên hai bên, ngày giờ,
  kết quả, lý do kết thúc. Mỗi ván một file mới, không đè file cũ.
- Ván vừa lưu được mở luôn lên bàn cờ (chế độ hai người, bàn xoay theo bên bạn cầm) để xem lại, chấm điểm, nhập vào kỳ phổ.
  Nếu trên bàn đang có ván khác thì ván đó được giữ, bấm **Xem ván vừa chơi** khi muốn mở.
- Trong lúc đang đánh, nước đi không hiện lên bàn cờ của app, engine và thư viện cờ tạm nghỉ tới khi xong ván.
- Ván chỉ vào xem thì không lưu, trừ khi tick ô tương ứng. Không ghi cờ úp.
- Cần Chrome, Chromium, Edge hoặc Brave (không dùng được Firefox); đặt `ZIGA_BROWSER` để chỉ định file chạy khác. Hồ sơ
  trình duyệt riêng ở `~/.local/share/ziga-chess-sp/browser` (dùng chung với app `ziga-chess-sp`), đăng nhập một lần là nhớ.
- App chỉ nghe dữ liệu ván cờ qua cổng DevTools trên máy này: không chèn mã vào trang, không gửi gì thay người chơi, bỏ qua
  gói đăng nhập và chat. Nếu Ziga đổi giao thức thì sửa `src/ziga/recorder.rs`.

## Xếp cờ, lưu và mở ván

- **Xếp cờ**: chọn quân ở bảng bên phải rồi bấm lên bàn cờ (bấm lại vào quân đó hoặc chuột phải để nhấc ra),
  chọn bên đi trước, rồi bấm "Bắt đầu chơi". Chương trình kiểm tra thế cờ hợp lệ: mỗi bên đúng một tướng trong cung,
  sĩ/tượng/tốt ở vị trí có thể có, không quá số quân, hai tướng không đối mặt, bên không tới lượt không bị chiếu.
  Có thể dán FEN vào ô FEN rồi bấm "Áp dụng FEN".
- **Lưu** (Ctrl+S) / **Mở** (Ctrl+O): file `.cotuong` dạng văn bản, gồm FEN thế xuất phát và các nước đi UCI:

  ```
  # Ván cờ tướng (co_tuong)
  FEN: rnbakabnr/9/1c5c1/p1p1p1p1p/9/9/P1P1P1P1P/1C5C1/9/RNBAKABNR w - - 0 1
  Moves: h2e2 h9g7
  # Nhật ký: 1. C2=5 n8+7
  ```

  Khi mở, chương trình đi lại từng nước và báo lỗi nếu có nước không hợp lệ. Cũng mở được file chỉ chứa một dòng FEN.
- **Chép FEN**: chép thế cờ hiện tại vào clipboard để dán sang phần mềm khác.

Trên Linux, hộp thoại chọn file dùng xdg-desktop-portal (đã có sẵn trên Ubuntu/Mint).

## Font chữ Hán

Font mặc định của egui không có chữ Hán. Chương trình tự tìm font CJK trong hệ thống
(Noto Sans CJK, WenQuanYi...). Nếu không tìm thấy thì quân cờ hiện chữ Việt (X, M, T, S, Tg, P, B).

Trên Ubuntu/Mint: `sudo apt install fonts-noto-cjk`.
Hoặc chỉ định font riêng: `XIANGQI_FONT=/đường/dẫn/font.ttf cargo run --release`.

## Cấu trúc

- `src/game.rs`: luật cờ, sinh nước đi, chiếu tướng, ký hiệu nước đi (Việt Nam và UCI), FEN, kiểm tra thế xếp, lưu/mở ván, test.
- `src/app.rs`: giao diện egui (vẽ bàn cờ, click, bảng điều khiển, nhật ký, điều khiển engine).
- `src/cloudbook.rs`: hỏi thư viện cờ chessdb.cn (luồng riêng, lưu đệm theo FEN).
- `src/kypho.rs`: kỳ phổ (cây phương án kèm ghi chú), đọc/ghi file `.kypho`.
- `src/record.rs`: biên bản ván đấu, đọc/ghi phần đầu file lưu.
- `src/review.rs`: chấm điểm ván (đánh giá thế cờ sau từng nước trong cây).
- `src/tree.rs`: cây nước đi (các nhánh), bố cục nhật ký.
- `src/survey.rs`: duyệt và chấm điểm mọi nước của một thế cờ (ba lượt).
- `src/engine.rs`: chạy PikaRust/Pikafish như tiến trình con, giao tiếp qua giao thức UCI.
- `src/ziga/`: chơi trên Ziga: mở trình duyệt và nghe dữ liệu (`browser.rs`), dựng lại ván (`recorder.rs`), lưu (`mod.rs`).
- `src/fonts.rs`: nạp font chữ Hán từ hệ thống.

## Đóng gói file .deb (Debian/Ubuntu)

```bash
bash packaging/build-deb.sh          # tạo dist/co-tuong_<phiên bản>_amd64.deb
sudo apt install ./dist/co-tuong_0.3.1_amd64.deb
```

Gói cài app vào `/opt/co-tuong/` (kèm `pikafish-engine/` gồm Pikafish và `pikafish.nnue`), lệnh `co-tuong`,
mục **Cờ tướng** trong menu ứng dụng (nhóm Trò chơi) và biểu tượng từ `icon/chinese_chess.ico`.
Gỡ: `sudo apt remove co-tuong`. Cấu hình của app (cấp độ, Threads/Hash…) nằm ở `~/.local/share/co_tuong/`.
Đổi biểu tượng thì chỉ cần thay file `.ico` rồi chạy lại script (`icon/chinese_chess.png`, dùng cho cửa sổ app, được tạo lại từ đó).
Script cần `cargo`, `dpkg-deb` và ImageMagick (`convert`). Phiên bản gói lấy từ `version` trong `Cargo.toml`.
Pikafish được phân phối theo GPL-3 (thông tin trong `/usr/share/doc/co-tuong/copyright`).


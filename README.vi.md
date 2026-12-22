# myharness

<p align="center">
  <img src="assets/myharness-icon.png" alt="Biểu tượng dự án myharness" width="160">
</p>

Tác tử lập trình Rust nhỏ gọn, hỗ trợ trò chuyện tương tác, chỉnh sửa mã nguồn có phê duyệt và biên dịch bản ứng viên qua các bước kiểm tra.

[English](README.md) · [Tiếng Việt](README.vi.md)

Mô tả lỗi cần sửa hoặc tính năng cần thêm trong chat, xem thay đổi được đề xuất, rồi phê duyệt các bước kiểm tra và biên dịch bản ứng viên riêng. Ứng dụng hiện tại có thể vẫn mở trong lúc sửa và biên dịch; hành vi mới chỉ có hiệu lực khi bạn tự chạy bản ứng viên. Đây là tự cải tiến có giám sát, không phải cam kết rằng LLM sửa được mọi lỗi.

Trình thiết lập riêng tư cho lần đầu dùng đã có trong mã nguồn hiện tại; khi cấu hình chưa sẵn sàng, bạn vẫn có thể dùng các lệnh cục bộ. Không nhập cài đặt Hermes hoặc lưu key vào kho mã.

Trạng thái: chat thường vẫn là mặc định, hỗ trợ liệt kê, đọc, lập kế hoạch, sửa và tạo tệp, định dạng Rust, rồi kiểm tra và tạo ứng viên có receipt sức khỏe. Journal JSONL riêng hỗ trợ `/resume` với lịch sử đã làm sạch; tool dang dở được cảnh báo và không chạy lại. `doctor --json` báo khả năng mà không in credentials. Chế độ riêng, bật tường minh bằng `myharness freehand`, cung cấp shell cần duyệt; nó không đổi công cụ hoặc mặc định của chat thường. Không tự kích hoạt ứng viên. Tuyến Chat Completions đã lưu vượt qua một nhiệm vụ sửa mã mẫu thật; tuyến XingchiAPI trước đây bị chặn theo chính sách máy khách.

Chạy lệnh từ thư mục kho mã đã clone. Môi trường đã kiểm là Windows native, có Rust/Cargo, Clippy, rustfmt, toolchain `x86_64-pc-windows-gnu` và `curl.exe` trong PATH. Chưa xác minh Linux hoặc macOS.
Tên project/package/binary là `myharness`. Giữ cách viết hoa thư mục `Myharness` theo yêu cầu của chủ dự án.

## Chế độ FreeHand

Bật chế độ tùy chọn bằng `myharness freehand` (hoặc `myharness.exe freehand` trên Windows). Chạy `myharness` không có subcommand vẫn mở chat thường. FreeHand chỉ cung cấp một tool cho model là `shell`: dùng PowerShell native trên Windows và Bash ở nơi khác.

Mỗi lệnh shell và mỗi lần cập nhật context đều cần host phê duyệt. Shell **không được sandbox** và dùng được quyền filesystem/mạng của tài khoản. Môi trường tiến trình con được rút gọn, bỏ `MYHARNESS_API_KEY`, nhưng lệnh được duyệt vẫn có thể đọc credential từ tệp trên đĩa. Ghi qua shell không tạo receipt của công cụ mã nguồn và không có rollback tự động.

Timeout của lệnh từ 1 đến 300 giây. Khi hết giờ, kết quả cảnh báo outcome không rõ vì lệnh có thể đã sửa tệp trước khi dừng; hãy kiểm tra workspace trước khi chạy lại. Lời gọi được duyệt và thành công với `context` không rỗng sẽ thay lịch sử hội thoại cũ, đồng thời giữ yêu cầu hiện tại và cặp gọi/kết quả tool. Context rỗng giữ nguyên lịch sử. FreeHand không tiếp tục lại session đã lưu.

Lệnh `/rebuild` dùng lại các cổng Cargo cố định hiện có và build một candidate riêng; nó không thay thế hoặc khởi động lại tiến trình đang chạy. Meter báo số byte context, số request và thời gian đã trôi qua, không phải token hoặc chi phí.

Biên nhận kiểm Task 1–3 ghi nhận sáu test FreeHand synthetic trong tổng số 175 test pass, cùng với fmt và Clippy pass. Không khẳng định live smoke FreeHand đã đạt. Lượt cập nhật tài liệu trên Linux này không chạy bộ FreeHand test dùng PowerShell.

## Bắt đầu

- [Mục lục tài liệu](docs/INDEX.md): toàn bộ hệ thống tài liệu dự án.
- [Kế hoạch triển khai](docs/procedures/build-plan.md): các mốc theo thứ tự với cổng nghiệm thu.
- [Kiến trúc](docs/knowledge/architecture.md): phạm vi, ranh giới khi chạy và yêu cầu an toàn.
- [Nghiên cứu](docs/reference/research.md): nguồn gốc và ba lựa chọn triển khai.
- [Quy tắc đóng góp](AGENTS.md): giới hạn dành cho lập trình viên hoặc tác tử tiếp theo.
- [Gói Cargo](Cargo.toml): cấu hình ứng dụng và lockfile cố định các phụ thuộc.

## Các quyết định ban đầu

Chọn cách 3: ứng dụng Rust nhỏ sở hữu chính sách thực thi và chỉ dùng phụ thuộc tối thiểu. Bản đầu dùng `curl.exe` cho HTTP trực tiếp, tránh cây phụ thuộc TLS lớn hơn trên Windows GNU. Rig vẫn là lựa chọn cần kiểm tương thích sau này, không phải phụ thuộc bắt buộc.

Giữ một nhà cung cấp và một vòng lặp lập trình do ứng dụng quản lý. Dùng lại chính sách mã nguồn, cổng phê duyệt và trình chạy Cargo. Có hướng dẫn prompt mở rộng dạng skills/plugins; chúng không phải plugin thực thi. TUI terminal được duyệt dùng ratatui/crossterm; không có GUI desktop, bộ lập lịch hoặc cơ sở dữ liệu vector.

## Môi trường phát triển đã kiểm

Ngày 2026-12-11, Rust 1.100.1 và Cargo được cài để kiểm dự án với target `x86_64-pc-windows-gnu`. Dự án dùng Rust LLD đi kèm và `link-self-contained=yes`; tập phụ thuộc hiện tại không yêu cầu cài Visual Studio hoặc GCC.

## Phạm vi Git

Chủ dự án cho phép GitHub công khai với tài liệu và thông điệp commit tiếng Anh–tiếng Việt, đồng thời giữ lịch sử cũ có ví dụ đường dẫn cục bộ. `Cargo.lock` thuộc kho ứng dụng; thông tin nhà cung cấp riêng, trạng thái khi chạy, sản phẩm biên dịch và phần còn dang dở không thuộc bản đưa lên. Công khai kho mã không đồng nghĩa phát hành binary, có kết quả GitHub Actions, cấp giấy phép tái sử dụng hoặc xác nhận an toàn toàn ứng dụng. Xem [CHANGELOG](docs/CHANGELOG.md) để biết bằng chứng và giới hạn.

## Bằng chứng xác minh

Kiểm ngày 2026-12-11 gồm định dạng, `cargo clippy --all-targets -- -D warnings`, toàn bộ 70 kiểm thử trong sáu bộ và biên dịch release Windows. Fixture ngoại tuyến kiểm hai giao thức API, nạp cấu hình/lịch sử, phê duyệt của host, đọc/sửa/tạo/liệt kê/định dạng, chẩn đoán lỗi, phản hồi không hợp lệ, thoát đường dẫn, giới hạn lượt và xử lý lượt bị gián đoạn. Rà soát độc lập phạm vi hướng dẫn trả lời thuần chữ đã đạt sau khi được phép thử lại phép đối chiếu; đó không phải kiểm toán toàn ứng dụng. Biên nhận chi tiết nằm trong [CHANGELOG](docs/CHANGELOG.md). Phải phân biệt fixture ngoại tuyến với các lần gọi nhà cung cấp thật bên dưới.

Ứng dụng release Responses cũ từng hoàn tất `/rebuild` ngay trong chat và tạo ứng viên A. A tự rebuild để tạo B. Cả hai trả lời `--help`; so sánh SHA-256 xác nhận release đang chạy và A không bị thay. Benchmark cache 10 lượt trước đó thuộc bản đầu nhỏ hơn; xem [bằng chứng M0 lịch sử](docs/procedures/build-plan.md#m0--toolchain-and-compatibility-spike), không coi là cam kết tốc độ cho bộ kiểm thử lớn hiện tại.

Kiểm Chat Completions thật ngày 2026-12-11: app release dùng đúng `provider.json` đã lưu, loại bỏ các biến môi trường ghi đè key/model/endpoint. Tuyến khi kiểm là `apihub.agnes-ai.com`, model `agnes-3.0-flash`, mode `chat_completions`. Chat một lượt trả đúng `MYHARNESS_OK`. Trong dự án Rust mẫu dùng một lần, model yêu cầu `read_file` có duyệt và trả canary của tệp, sau đó yêu cầu `rebuild` có duyệt. Các bước định dạng/Clippy/kiểm thử/biên dịch thật đạt, bản ứng viên in cùng canary. Hash xác nhận tệp nhà cung cấp, harness đang chạy và mã fixture không đổi. Rà soát giao thức độc lập không có lỗi chặn. Tương thích Responses được kiểm ngoại tuyến, không có phép kiểm Responses thật mới.

Ranh giới fixture: một lần biên dịch dưới thư mục scratch của Hermes gặp Windows `Access is denied` trên tệp Cargo dù Cargo trực tiếp chạy được. Cùng app và luồng build đạt trong fixture dự án `target/test-work/live-provider-fixture` mà không đổi ACL hoặc cài đặt bảo mật. Chưa xác định nguyên nhân khác biệt đường dẫn; kết quả này không chứng minh hỗ trợ mọi thư mục bị bảo vệ.

Kiểm tự chỉnh sửa thật: `tests/live_self_edit.py --config <private-config-path>` chỉ định đúng cấu hình và loại bỏ ghi đè tuyến/key/model/Cargo bằng `MYHARNESS_*`. Sau bốn sửa lỗi từ rà soát, tác vụ được chạy lại với release đã sửa trong `target/test-work/live-self-edit-1796993953873099200`. Model thật yêu cầu đọc, sửa chính xác và rebuild có duyệt. Host chỉ thay giá trị trả về dự kiến, lưu và kiểm biên nhận trước/sau, vượt qua Cargo thật và tạo ứng viên in `MYHARNESS_SELF_EDIT_OK`. Hash cấu hình và harness đang chạy không đổi. Đây là tác vụ mẫu thật, không phải phản hồi giả lập hoặc bằng chứng mọi thay đổi sau này đều thành công. Script chỉ chạy khi chủ động chọn, tiêu tốn yêu cầu API và không nằm trong `cargo test`.

Release đã sửa cũng hoàn tất `/rebuild` → A, rồi A hoàn tất `/rebuild` → B trong chính kho Myharness. Cả hai ứng viên có công cụ chỉnh sửa mới trong `--help`. So sánh SHA-256 xác nhận binary đang chạy và mọi tệp Rust source/test được kiểm không đổi trong lúc biên dịch.

## Biên dịch và chạy bằng Windows PowerShell

Biên dịch trong kho đã clone rồi mở app. Không biên dịch đè binary chính đang mở; dùng chức năng ứng viên riêng. Chat native có thể chuyển sang ứng viên đã kiểm qua /update sau khi bạn xác nhận. /resume chỉ khôi phục lịch sử journal đã làm sạch, không khôi phục read snapshots hoặc kết quả tool đầy đủ.

```powershell
cargo fmt -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --locked --release
.\target\release\myharness.exe
```

Thêm `--offline` vào lệnh Clippy, kiểm thử và build nếu mọi phụ thuộc trong lockfile đã có cache. Người đang dùng app cũ có thể giữ app mở, rồi chuyển sang bản ứng viên đã kiểm khi sẵn sàng.

Chạy không tham số hoặc myharness.exe chat sẽ mở TUI trong terminal native. Khi stdin/stdout được chuyển hướng, app giữ REPL văn bản thuần và scrollback. Enter gửi một dòng; nhãn người nói phân biệt input với nội dung model.

```text
--- You ---
you> Explain your agent loop.
system> Waiting for model...

--- Myharness ---
agent> The loop sends your prompt to the configured provider.
agent> Tools require your approval before they run.
```

Đây là ví dụ bố cục, không phải câu trả lời model đã lưu. Mỗi dòng trả lời model có tiền tố agent>; phê duyệt và kết quả công cụ dùng tool>, còn system> đánh dấu trạng thái và lỗi cục bộ. Chat khi chuyển hướng vẫn là văn bản thuần có scrollback. Chat trong terminal native dùng TUI ratatui với alternate screen, vùng nhập cố định và dòng trạng thái cục bộ. Ký tự điều khiển terminal và ký tự định dạng hướng chữ trong phần model được hiện thành escape. Đây là xử lý hiển thị, không lọc nội dung hoặc thay lịch sử nhà cung cấp. Chat một lượt giữ nguyên đầu ra.

Hướng dẫn chung cho cả hai API yêu cầu trả lời hội thoại bằng văn bản thuần: không heading Markdown, nhấn mạnh, backtick, code fence, bảng pipe hay dấu bullet trang trí. Có thể dùng đoạn ngắn, bước đánh số hoặc mã thụt dòng. Không bóc ký hiệu khỏi văn bản trả về, không sửa mã, tham số công cụ, nội dung tệp hoặc tài liệu Markdown được yêu cầu; model vẫn có thể bỏ qua hướng dẫn. Hai lượt chat thật của ứng viên không có các marker Markdown phổ biến với đúng cấu hình đã lưu. Hash cấu hình riêng và binary đang chạy/ứng viên không đổi.

Trong thanh nhập:

```text
/rebuild
y
/exit
```

`/rebuild` không gọi API, kể cả khi nhà cung cấp lỗi. Chỉ duyệt `y` sau khi kiểm workspace và lệnh Cargo hiển thị. `/clear` xóa hội thoại trong RAM và bắt buộc sau lượt model bị gián đoạn. `/quit` cũng thoát.

Ở `you>`, mô tả thay đổi trực tiếp. Ví dụ:

```text
Read your CLI and agent loop. Add a /status command that shows the current model and conversation length. Add a regression test, format, and rebuild.
```

Model có thể xem và thay mã context, vòng lặp, công cụ, lớp nhà cung cấp và mã UI tương lai. Mỗi lần liệt kê/đọc, sửa chính xác hoặc tạo tệp, định dạng và rebuild đều cần host hỏi duyệt. Xem đường dẫn và diff trước khi trả lời `y`; model không tự cấp quyền. Sửa tệp cũ cần một lần đọc có duyệt, một khớp chính xác duy nhất và nội dung chưa đổi. Tạo tệp không ghi đè. Build lỗi trả chẩn đoán để model thử sửa trong ngân sách lượt; không tự hoàn tác mã nguồn.

Sau build thành công, ứng viên được chọn trong một trong ba thư mục target/myharness-build-a, target/myharness-build-b hoặc target/myharness-build-c để tách khỏi binary đang chạy. Hãy xem lại trước khi dùng; chat native có thể chuyển phiên qua /update sau xác nhận, còn lệnh rebuild trực tiếp cần bạn tự chạy ứng viên.

Các lệnh PowerShell khác:

```powershell
.\target\release\myharness.exe --help
.\target\release\myharness.exe chat "hello"
.\target\release\myharness.exe rebuild
.\target\release\myharness.exe improve "propose a small change"
```

`chat "prompt"` chỉ trả văn bản. `rebuild` trực tiếp là yêu cầu build cục bộ rõ ràng nên không hỏi duyệt thêm. `improve` gửi `Cargo.toml`, `src/main.rs`, `tests/cli.rs` và mục tiêu cho nhà cung cấp, rồi lưu đề xuất trong `.myharness/proposals`; không chỉnh mã nguồn. Chưa kiểm tạo đề xuất trong phép smoke thật mới.

Để biên dịch lại binary chính, chạy `cargo build --release` khi binary đó đã đóng. Khi phát triển, `cargo run -- chat` mở cùng REPL. Cargo phải nằm trong PATH.

## Cấu hình nhà cung cấp riêng

Tạo và quản lý JSON riêng bên ngoài mọi kho mã nguồn. Vị trí mặc định:

`%LOCALAPPDATA%\myharness\provider.json`

Giới hạn quyền tệp/thư mục cho tài khoản Windows của bạn và SYSTEM trước khi nhập key thật. Cấu hình trên máy phát triển được kiểm quyền như vậy và không được phân phối. Harness chỉ đọc cấu hình của chính nó, không đọc Hermes. Không dán tệp hoặc key vào chat, lệnh shell, source, log hoặc Git. Lưu cấu hình không chứng minh key, quyền model hoặc function calling hoạt động; yêu cầu API có thể phát sinh phí và tiết lộ dữ liệu.

`MYHARNESS_CONFIG` chọn JSON riêng khác. `MYHARNESS_API_KEY` và `MYHARNESS_MODEL` ghi đè giá trị tệp. Ghi đè `MYHARNESS_BASE_URL` cần key ghi đè rõ ràng để không âm thầm gửi key đã lưu sang endpoint khác. Nếu không có base URL thì dùng `https://api.openai.com/v1`. App hỗ trợ Responses và Chat Completions tương thích OpenAI trực tiếp, không gọi Codex CLI.

### Thiết lập Chat Completions

Đóng app rồi mở tệp riêng trong PowerShell:

```powershell
notepad "$env:LOCALAPPDATA\myharness\provider.json"
```

Dùng cấu trúc bên dưới, thay endpoint, model và key ngay trên máy. Không dán key thật vào chat hoặc kho mã:

```json
{
  "name": "My provider",
  "base_url": "https://api.example.com/v1",
  "model": "YOUR-MODEL-ID",
  "api_key": "ENTER-YOUR-KEY-LOCALLY",
  "api_mode": "chat_completions",
  "extra_headers": {},
  "extra_body": {}
}
```

`base_url` là API root do nhà cung cấp công bố, thường kết thúc bằng `/v1`; không thêm `/chat/completions` vì app tự nối. `api_mode` phải đúng `chat_completions`, hoặc `responses`/`codex_responses` cho `/responses`. Bỏ trường này giữ mặc định cũ `codex_responses`. Đổi giao thức không cấp quyền model khác hoặc vượt chính sách máy khách.

Khởi động lại để nạp thay đổi. Kiểm từ thư mục dự án:

```powershell
.\target\release\myharness.exe chat "Reply with exactly: MYHARNESS_OK"
```

Chat Completions dùng JSON không streaming và một lựa chọn. Công cụ tương tác cần model/nhà cung cấp hỗ trợ function calling; cổng duyệt host giữ nguyên. Tham số bổ sung nằm trong `extra_body`; không mang tham số chỉ dành cho Responses sang cấu hình Chat Completions. Biến môi trường vẫn được ưu tiên hơn tệp.

### Kết quả XingchiAPI trước đây

Yêu cầu từ binary release thật trả:

```text
error: client_not_allowed: this provider must authorize Myharness as a client; no tools were executed
```

Đây là từ chối theo chính sách máy khách, không phải chẩn đoán thiếu key. Dùng tuyến được phép hoặc xin nhà cung cấp cho Myharness hoạt động. App giữ danh tính `myharness/0.1.0`, không giả danh máy khách khác để vượt hạn chế.

## Phạm vi và giới hạn

- Lịch sử chat thông thường ở RAM; /resume khôi phục journal JSONL riêng đã làm sạch. Kết quả và tham số tool được che trong journal. Khi lần trước bị ngắt giữa tool-call, /resume bỏ call chưa có kết quả, báo trạng thái chưa rõ và không chạy lại công cụ. Không có compaction theo token, công cụ xóa/đổi tên tệp, cài package hoặc shell tùy ý.
- Chính sách source cho phép `README.md`, `AGENTS.md`, `Cargo.toml`, `Cargo.lock`, `package.json`, `package-lock.json`, `tsconfig.json`, `vite.config.ts`, `index.html` ở gốc. Dưới `src`, `tests`, `docs`, `gui`, `ui`, `web`, `assets`, cho phép `.rs`, `.md`, `.toml`, `.json`, `.html`, `.css`, `.js`, `.jsx`, `.mjs`, `.ts`, `.tsx`, `.svg`, `.txt`, `.yml`, `.yaml`. Mỗi lần đọc/ghi tối đa 64 KiB. Chặn đường dẫn ẩn/riêng/giống thông tin xác thực, binary, sản phẩm build, tên thiết bị Windows và ADS. Đây không phải quét bí mật: source vẫn có thể chứa key, cần xem trước khi duyệt gửi. `provider.json` riêng nằm ngoài vùng source có thể sửa; sửa lớp tích hợp ở `src/provider.rs`, không sửa tệp key.
- `list_files` chỉ liệt kê tên hợp lệ trong một thư mục, tối đa 200 kết quả và quét 2.000 mục; không đọc nội dung. Duyệt thư mục con nếu kết quả bị giới hạn.
- Sửa/tạo chính xác ghi và flush intent trước/sau trong `%LOCALAPPDATA%\myharness\edits` trước khi thay source, rồi chỉ đổi sang `.applied.json` khi đọc lại đúng bytes. `MYHARNESS_STATE_DIR` chọn nơi khác; phải riêng tư, ngoài Git. Thư mục mặc định được kiểm chỉ owner/SYSTEM trên máy phát triển. Biên nhận có nội dung source và giữ đến khi bạn xóa. `.pending.json` là kết quả chưa rõ: so `before`/`after` với tệp thật trước lần sửa tiếp. Startup báo tối đa 20 pending và cảnh báo nếu quá 10.000 mục; phải kiểm thủ công, không phát lại. Không có rollback, dọn tự động, giao dịch đa tệp hoặc cam kết bền vững khi mất điện.
- `format` được duyệt riêng cho toàn workspace Rust. Nó xóa read snapshot và có thể đổi nhiều tệp không có biên nhận riêng từng tệp. Đọc lại trước khi sửa tiếp. Có thể viết UI source, nhưng checker chỉ chạy Rust, không kiểm npm/browser.
- Mỗi phản hồi model có thể chứa tối đa tám tool-call. Myharness kiểm tra cả batch trước rồi thực thi tuần tự; phê duyệt của host và giới hạn lượt vẫn áp dụng. Mặc định tối đa 32 yêu cầu model mỗi lượt. MYHARNESS_MAX_STEPS nhận 1 đến 128; sai thì dùng 32. Request tối đa 512 KiB, response tối đa 4 MiB. Responses gom event đến khi hoàn tất; Chat Completions dùng JSON không streaming và hỗ trợ batch tool_calls, nhưng không hỗ trợ function_call kiểu cũ, ảnh hoặc âm thanh.
- Rebuild chạy định dạng, Clippy, kiểm thử, release, smoke --help, fingerprint binary/source và ghi receipt sức khỏe riêng; lỗi dừng các bước sau. Ba thư mục candidate giữ binary đang chạy riêng khỏi binary thay thế. /update trong chat native cần receipt khớp và xác nhận riêng của host.
- Process build nhận môi trường hạn chế, Windows Job Object, timeout và tối đa 256 KiB mỗi luồng output. stdout/stderr Cargo vẫn được in thô, chưa escape điều khiển terminal; chỉ chạy workspace đáng tin và không coi toàn output là UI host đã làm sạch. `MYHARNESS_BUILD_TIMEOUT_SECS` nhận 1–3600 mỗi lệnh, mặc định 300; `MYHARNESS_TIMEOUT_SECS` cho API mặc định 120.
- Chỉ hỗ trợ workspace tin cậy của một người dùng. Cargo có thể chạy build script và đọc tệp theo tài khoản Windows: đây không phải sandbox. Chưa loại bỏ thay đường dẫn đồng thời ác ý hoặc race giữa spawn và gắn Job Object. Chưa kiểm vòng đời khi nhấn Ctrl+C thủ công.

Chủ dự án chưa chọn giấy phép. Không cấp giấy phép tái sử dụng cho mã gốc của dự án. Chọn giấy phép trước khi phân phối công khai; giấy phép phụ thuộc không tự cấp phép mã dự án.

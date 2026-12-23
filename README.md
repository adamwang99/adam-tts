# Adam TTS

Đọc văn bản thành tiếng Việt và tiếng Anh, clone giọng của bạn, làm ngay trên
máy Windows. Văn bản và giọng nói không gửi đi đâu.

> Miễn phí cho mục đích phi thương mại. Muốn dùng để kinh doanh, hãy mở một
> issue tên "Commercial licence". Xem [LICENSE.md](LICENSE.md).

## Tải về

Vào [Releases](https://github.com/adamwang99/adam-tts/releases/latest), tải tệp
`-setup.exe` rồi mở để cài. Cần Windows 10 hoặc 11, bản 64-bit. Bộ cài chưa có
chữ ký số nên Windows có thể hỏi lại trước khi cho mở. Lần đầu chạy, app tải bộ
đọc từ Hugging Face; sau đó không cần mạng.

Đang dùng bản cũ thì cứ mở bộ cài mới: nó tự gỡ bản cũ và giữ nguyên giọng, dự
án, cài đặt. Từ bản 3.4.0, app tự tải bản mới khi có mạng và tự nâng cấp lúc bạn
đóng app; muốn sớm hơn thì bấm "Nâng cấp ngay" ở cuối thanh menu. Có thể tắt trong
Cài đặt. Trước mỗi lần nâng cấp, app chép giọng, danh sách dự án và cài đặt sang
thư mục `before-update`. Bản miễn phí không cần mã kích hoạt.

## Làm được gì

- **Tạo giọng nói:** dán văn bản, mở tệp, nghe lại và sửa từng đoạn, đọc chậm
  rãi hoặc nói thầm.
- **Biểu cảm:** chèn tiếng cười, thở dài, hắng giọng vào lời của giọng Việt, và tiếng suỵt bằng hơi gió.
- **Độ to chuẩn:** tệp xuất ở −16 LUFS cho podcast hoặc −14 LUFS cho YouTube, TikTok.
- **Lồng tiếng SRT:** đọc khớp mốc thời gian của phụ đề.
- **Clone giọng:** từ một đoạn ghi âm ngắn, có bước xác nhận quyền dùng giọng.
- Từ điển phát âm, ảnh đại diện cho giọng, xuất WAV, MP3, M4A và phụ đề.

Bản miễn phí làm mỗi lượt một tệp, dài tối đa 30 phút, và giữ một giọng clone.
Chạy hàng loạt, kịch bản nhiều giọng, tệp dài hơn và chuyển dữ liệu sang máy mới
thuộc bản Pro, đang được chuẩn bị. Bản 3.3.0 trở về trước có kịch bản nhiều
giọng miễn phí; từ bản 3.4.0 phần này chuyển sang Pro.

Có sẵn 228 giọng đọc được cả tiếng Việt và tiếng Anh, cùng 19 giọng tiếng Anh.
Đánh dấu yêu thích để tìm lại nhanh. 228 giọng này do máy clone từ mẫu tiếng nước
ngoài, nên có giọng còn lơ lớ khi đọc tiếng Việt. Bạn cũng có thể clone giọng của
mình, hoặc giọng mà chủ giọng đã đồng ý.

Tới bản 3.1.1 app mang tên Chicken TTS. Bộ cài mới tự thay bản đó.

## Build from source

Needs Windows 10 or 11, [Rust](https://rustup.rs), Node.js 20 or newer, and the
Microsoft C++ build tools.

```
cd app
npm install
npx tauri build --no-bundle      # target/release/adam-tts.exe
```

The models are downloaded by the app on first use. Each file is pinned to a
revision and a SHA-256.

```
cargo test --release --workspace
cd app && npm run check
```

## Layout

| Path | What it is |
|------|------------|
| `crates/vieneu-core` | Vietnamese engine, VieNeu-TTS v3 Turbo on ONNX Runtime |
| `crates/pocket-core` | English engine, Kyutai Pocket TTS |
| `crates/studio-core` | The application: text, voices, tasks, rendering, export |
| `app/src-tauri` | Window and commands |
| `app/src` | The UI, plain TypeScript |

Settings, voices and tasks are kept in `%LOCALAPPDATA%\ChickenTTS`, or in the
folder named by `CHICKEN_TTS_DATA`.

## Use voices responsibly

Clone only your own voice, or one whose owner agreed. Do not impersonate people
or mislead listeners. Exported files carry an "AI-generated" note.

## Credits

[VieNeu-TTS](https://huggingface.co/pnnbao-ump/VieNeu-TTS-v3-Turbo) (Apache 2.0),
[vieneu-tts-rs](https://github.com/tinwritescode/vieneu-tts-rs) (Apache 2.0),
[Pocket TTS](https://github.com/kyutai-labs/pocket-tts) (code MIT, model CC BY 4.0),
voices from Kyutai's [Unmute Voice Donation](https://huggingface.co/kyutai/tts-voices) (CC0),
[DiceBear](https://www.dicebear.com) (MIT), with pictures by Johan Melin,
Pablo Stanley and Microsoft.

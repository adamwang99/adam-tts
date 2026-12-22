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

## Làm được gì

- **Tạo giọng nói:** dán văn bản, mở tệp, nghe lại và sửa từng đoạn.
- **Kịch bản nhiều giọng:** mỗi nhân vật một giọng, kèm chậm rãi và nói thầm.
- **Biểu cảm:** chèn tiếng cười, thở dài, hắng giọng vào lời của giọng Việt, và tiếng suỵt bằng hơi gió.
- **Độ to chuẩn:** tệp xuất ở −16 LUFS cho podcast hoặc −14 LUFS cho YouTube, TikTok.
- **Lồng tiếng SRT:** đọc khớp mốc thời gian của phụ đề.
- **Clone giọng:** từ một đoạn ghi âm ngắn, có bước xác nhận quyền dùng giọng.
- Từ điển phát âm, ảnh đại diện cho giọng, xuất WAV, MP3, M4A và phụ đề.

Bản này **không có sẵn giọng Việt**: hãy clone giọng của bạn, hoặc giọng mà chủ
giọng đã đồng ý. Giọng tiếng Anh tải được trong app.

Cửa sổ và tệp chạy của app hiện mang tên Chicken TTS.

## Build from source

Needs Windows 10 or 11, [Rust](https://rustup.rs), Node.js 20 or newer, and the
Microsoft C++ build tools.

```
cd app
npm install
npx tauri build --no-bundle      # target/release/chicken-tts.exe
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
[DiceBear](https://www.dicebear.com) (MIT), with pictures by Johan Melin,
Pablo Stanley and Microsoft.

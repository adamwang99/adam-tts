// The page about the app and the people behind it. Its order and the block
// on Adam Uses AI follow the shared standard, so every app says the same.
import { api } from "./api";
import logo from "./logo.png";
import { app } from "./state";
import { attempt, h } from "./ui";
import { site } from "./upgrade";

const PAIRS = [
  ["Văn bản và giọng nói được gửi lên máy chủ.", "Đọc và clone giọng ngay trên máy bạn. Tải bộ đọc xong là không cần mạng."],
  ["Tính tiền theo số ký tự.", "Không đếm ký tự, không có lượt dùng trong ngày."],
  ["Sai một câu phải làm lại cả bài.", "Đọc lại riêng đoạn chưa ưng, các đoạn khác giữ nguyên."],
  ["Đưa giọng ai lên cũng clone được.", "Hỏi quyền dùng giọng trước khi tạo, và lưu lại lời xác nhận."],
  ["Tệp xuất ra không cho biết là giọng AI.", "Ghi “AI-generated” trong thông tin của tệp."],
];

const QUESTIONS = [
  "Làm nhanh hơn và ít sai hơn không?",
  "Giảm được chi phí thật không?",
  "Lặp lại được, đo được, mở rộng được không?",
];

const link = (text: string, url: string) =>
  h("button", { class: "btn link", type: "button", onclick: () => void attempt(() => api.openSite(url)) }, text);

export function aboutPage() {
  const el = h("div", { class: "page narrow about" },
    h("header", { class: "about-head" }, h("img", { src: logo, alt: "" }),
      h("div", {}, h("h1", {}, "Adam TTS"), h("p", {}, "Đọc văn bản và clone giọng ngay trên máy của bạn."),
        h("small", {}, `Phiên bản ${app.version} · ${app.pro ? "bản Pro" : "bản miễn phí"}`))),
    h("section", { class: "card" },
      h("h2", {}, "Vì sao có app này"),
      h("div", { class: "pairs" }, h("strong", {}, "Nhiều nơi khác"), h("strong", {}, "App này"),
        PAIRS.flatMap(([other, ours]) => [h("p", { class: "muted" }, other), h("p", {}, ours)])),
      h("p", { class: "notice" }, "Đây là giọng AI. App có lúc đọc sai, và chưa thay được người đọc ở những câu cần diễn xuất. Hãy nghe lại trước khi đăng.")),
    h("section", { class: "card" },
      h("div", {}, h("h2", {}, "Về Adam Uses AI"), h("p", { class: "slogan" }, "Học có chọn lọc • Làm có mục tiêu.")),
      h("p", {}, "Adam Uses AI do ", h("strong", {}, "Adam Wang"), " sáng lập. Anh có hơn 20 năm điều hành doanh nghiệp. Chúng tôi chỉ bán skill và app AI mà chính mình đã dùng vào việc thật trước."),
      h("div", {}, h("strong", {}, "Ba câu chúng tôi hỏi mỗi công cụ"), h("ol", {}, QUESTIONS.map((q) => h("li", {}, q)))),
      h("p", {}, h("strong", {}, "Công ty một người, nhiều agent: "), "Adam đặt hướng và duyệt kết quả; đội agent AI lo nghiên cứu, viết mã, kiểm thử. App này cũng được làm như vậy."),
      h("div", { class: "row wrap links" },
        link("adamusesai.com", site("/vi", "gioi-thieu")),
        link("Giới thiệu Adam Wang", site("/vi/about", "gioi-thieu")),
        link("Mọi sản phẩm", site("/vi/skills", "gioi-thieu")),
        link("Cộng đồng Facebook", "https://www.facebook.com/groups/931272648865049"))),
    h("section", { class: "card" },
      h("h2", {}, "Hỗ trợ và bản quyền"),
      h("p", {}, "Bản này miễn phí cho mục đích phi thương mại: mỗi lượt một tệp, dài tối đa 30 phút, một giọng clone."),
      h("p", {}, "Văn bản, giọng mẫu và tệp âm thanh nằm trên máy bạn.  " + "App chỉ dùng mạng để tải bộ đọc và tự nâng cấp."),
      h("div", { class: "row wrap links" },
        link("Hướng dẫn và hỗ trợ", site("/vi/news/ho-tro", "gioi-thieu")),
        link("Báo lỗi trên GitHub", "https://github.com/adamwang99/adam-tts/issues")),
      h("small", {}, "Ghi công: VieNeu-TTS (Apache 2.0); giọng hiến từ Unmute Voice Donation của Kyutai (CC0), danh sách ở Thư viện giọng, mục Nguồn giọng; Pocket TTS của Kyutai (mã MIT, mô hình CC BY 4.0); phông chữ Be Vietnam Pro và Playfair Display (OFL). Giấy phép đầy đủ nằm trong thư mục licenses của app.")),
    h("footer", { class: "muted" }, `© ${new Date().getFullYear()} Adam Uses AI · adamusesai.com · Học có chọn lọc • Làm có mục tiêu.`));
  return { el };
}

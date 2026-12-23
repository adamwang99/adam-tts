// What the free edition leaves to Pro, and the window that says so.
import { api } from "./api";
import { attempt, button, dialog, h, icon } from "./ui";

/** The refusals of the core, see `edition.rs`. */
const REASONS = {
  PRO_BATCH: ["Làm nhiều tệp một lượt", "Bản miễn phí làm mỗi lượt một tệp. Hãy bỏ dấu || hoặc mở từng tệp một."],
  PRO_SCRIPT: ["Kịch bản nhiều giọng", "Mỗi nhân vật một giọng, đọc cả đoạn hội thoại trong một lượt. Phần này có trong bản Pro."],
  PRO_LENGTH: ["Tệp dài hơn 30 phút", "Bản miễn phí làm tệp dài tối đa 30 phút. Hãy chia nội dung thành các phần ngắn hơn."],
  PRO_CLONE: ["Nhiều giọng clone", "Bản miễn phí giữ một giọng clone. Muốn tạo giọng khác, hãy xoá giọng cũ trong Thư viện giọng."],
  PRO_SHUTDOWN: ["Tắt máy khi xong việc", "Để máy chạy hết hàng đợi qua đêm rồi tự tắt. Phần này có trong bản Pro."],
  PRO_DATA: ["Chuyển sang máy mới", "Xuất dự án, giọng clone, giọng yêu thích, từ điển và cài đặt ra một tệp có mật khẩu, rồi nhập lại ở máy khác. Phần này có trong bản Pro."],
} as const;

export type Reason = keyof typeof REASONS;

const PRO = [
  "Chạy hàng loạt nhiều tệp",
  "Kịch bản nhiều giọng",
  "Đọc và lồng tiếng SRT dài hơn 30 phút",
  "Clone nhiều giọng",
  "Tự tắt máy khi xong hết việc",
  "Chuyển toàn bộ dữ liệu sang máy mới",
  "Quyền dùng cho việc kinh doanh",
];

let shown = false;

export const reasonIn = (message: string) => (Object.keys(REASONS) as Reason[]).find((code) => message.includes(code));
export const reasonText = (reason: Reason) => REASONS[reason][1];

export function offerPro(reason: Reason) {
  if (shown) return;
  shown = true;
  const [title, text] = REASONS[reason];
  const d = dialog(title, [
    h("p", {}, text),
    h("div", { class: "pro-list" }, h("strong", {}, "Bản Pro có thêm"), h("ul", {}, PRO.map((line) => h("li", {}, icon("check", 16), line)))),
    h("p", { class: "muted" }, "Bản Pro đang được chuẩn bị, chưa mở bán. Tin mới có ở adamusesai.com."),
    h("div", { class: "actions" },
      button("Xem adamusesai.com", null, () => void attempt(() => api.openSite(site("/vi", "nang-cap")))),
      button("Đã hiểu", "check", () => d.close(), "primary")),
  ], { onclose: () => (shown = false) });
}

/** A page of the website, marked so visits from the app can be counted. */
export const site = (path: string, campaign: string) =>
  `https://adamusesai.com${path}?utm_source=adam-tts&utm_medium=app&utm_campaign=${campaign}`;

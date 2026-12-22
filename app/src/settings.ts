// The pronunciation dictionary page and the settings page.
import { open } from "@tauri-apps/plugin-dialog";
import { api, type Entry, type Loudness, type Settings } from "./api";
import { installCard } from "./home";
import { app, refresh, saveSettings } from "./state";
import {
  attempt, button, bytes, confirmDialog, details, empty, field, h, iconButton, num, segmented, select, slider, times, toast,
} from "./ui";

export function dictionaryPage() {
  let entries: Entry[] = app.dictionary.map((e) => ({ ...e }));
  const rows = h("div", { class: "dictionary" });
  let saving: number | undefined;
  const save = () => {
    clearTimeout(saving);
    saving = window.setTimeout(() => void attempt(async () => {
      const kept = entries.filter((e) => e.from.trim());
      await api.setDictionary(kept);
      app.dictionary = kept;
    }), 400);
  };

  function row(entry: Entry) {
    const from = h("input", { type: "text", value: entry.from, placeholder: "Từ viết", "aria-label": "Từ viết", oninput: () => { entry.from = from.value; save(); } });
    const to = h("input", { type: "text", value: entry.to, placeholder: "Cách đọc", "aria-label": "Cách đọc", oninput: () => { entry.to = to.value; save(); } });
    const exact = h("input", { type: "checkbox", class: "check", checked: entry.matchCase, onchange: () => { entry.matchCase = exact.checked; save(); } });
    return h("div", { class: "entry" }, from, h("span", { class: "muted" }, "đọc là"), to,
      h("label", { class: "row" }, exact, h("small", {}, "Đúng chữ hoa")),
      iconButton("Xoá", "trash", () => { entries = entries.filter((e) => e !== entry); paint(); save(); }));
  }

  const paint = () => rows.replaceChildren(...(entries.length ? entries.map(row)
    : [empty("book", "Từ điển trống", "Thêm tên riêng, thương hiệu hay từ viết tắt mà giọng đọc chưa đúng.")]));
  const add = () => {
    entries.unshift({ from: "", to: "", matchCase: false });
    paint();
    rows.querySelector("input")?.focus();
  };
  paint();
  const el = h("div", { class: "page narrow" },
    h("header", { class: "page-head" }, h("h1", {}, "Từ điển phát âm"), h("div", { class: "row" },
      details("Cách hoạt động", () => h("p", {}, "App thay từ trước khi đọc, ví dụ “ChatGPT” đọc là “chát gi pi ti”. Phụ đề vẫn giữ chữ gốc. Cụm dài được ưu tiên hơn cụm ngắn.")),
      button("Thêm từ", "plus", add, "primary"))),
    h("section", { class: "card" }, rows));
  return { el };
}

export function setTheme(theme: string) {
  localStorage.setItem("theme", theme);
  const dark = theme === "dark" || (theme === "system" && matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

export const savedTheme = () => localStorage.getItem("theme") ?? "light";

export function settingsPage(onengines: () => void) {
  const el = h("div", { class: "page narrow" });
  const meters = h("div", { class: "meters" });
  const folder = h("code", {}, app.outputDir);
  let timer: number | undefined;

  const meter = (label: string, value: string, percent: number | null) =>
    h("div", {}, h("div", { class: "row between" }, h("span", { class: "label" }, label), h("span", { class: "tabular" }, value)),
      percent !== null && h("div", { class: "bar" }, h("i", { style: `width:${percent}%` })));

  async function measure() {
    if (el.hidden) return;
    const m = await api.machine();
    const memory = (m.memoryUsed / m.memoryTotal) * 100;
    meters.replaceChildren(
      meter("CPU", `${num(m.cpuPercent)}% · ${app.cores} luồng`, m.cpuPercent),
      meter("RAM", `${bytes(m.memoryUsed)} / ${bytes(m.memoryTotal)}`, memory),
      meter("App đang dùng", bytes(m.appMemory), null),
      meter("Ổ đĩa còn trống", bytes(m.diskFree), null));
  }

  function paint() {
    const s = app.settings;
    const set = (change: Partial<Settings>) => saveSettings(change);
    const engines = app.vietnamese.installed && app.english.installed
      ? h("section", { class: "card" }, h("h2", {}, "Bộ giọng đọc"), h("p", { class: "muted" }, `Đã cài đủ tiếng Việt và tiếng Anh, ${bytes(app.vietnamese.bytes + app.english.bytes)}.`))
      : installCard(() => void attempt(async () => { await refresh(); paint(); onengines(); }));
    el.replaceChildren(
      h("header", { class: "page-head" }, h("h1", {}, "Cài đặt")),
      engines,
      h("section", { class: "card" },
        h("h2", {}, "Xuất tệp"),
        h("div", { class: "row between wrap" }, h("div", { class: "field" }, h("span", { class: "label" }, "Thư mục lưu"), folder),
          button("Đổi", "folder", () => void attempt(async () => {
            const picked = await open({ directory: true, defaultPath: app.outputDir });
            if (!picked) return;
            app.settings.outputDir = picked;
            await api.setSettings(app.settings);
            app.outputDir = picked;
            folder.textContent = picked;
          }))),
        h("div", { class: "row wrap grow" },
          field("Chất lượng MP3 và M4A", select(String(s.kbps), [["128", "128 kbps"], ["192", "192 kbps"], ["256", "256 kbps"], ["320", "320 kbps"]], (v) => set({ kbps: Number(v) })),
            "M4A tối đa 192 kbps"),
          field("Độ to của tệp", select<Loudness>(s.loudness, [["podcast", "Sách nói, podcast (−16 LUFS)"], ["video", "YouTube, TikTok (−14 LUFS)"], ["keep", "Giữ nguyên"]], (loudness) => set({ loudness })),
            "Áp dụng cho tệp xuất từ lúc này"),
          slider("Tăng tốc tối đa khi lồng SRT", { min: 1, max: 2, step: 0.05, value: s.maxFit, show: times }, (v) => set({ maxFit: v })).el)),
      h("section", { class: "card" },
        h("div", { class: "row between" }, h("h2", {}, "Hiệu năng"),
          details("Chọn số luồng", () => h("p", {}, "Mỗi luồng đọc một đoạn riêng và cần thêm khoảng 1 GB RAM. Máy yếu nên để 1. App tự chọn mức phù hợp khi cài lần đầu."))),
        h("div", { class: "row wrap grow" },
          slider("Đọc song song", { min: 1, max: 8, step: 1, value: s.workers, show: (v) => `${v} đoạn` }, (v) => set({ workers: v })).el,
          slider("Nhân CPU mỗi đoạn", { min: 1, max: 12, step: 1, value: s.threads, show: (v) => String(v) }, (v) => set({ threads: v })).el),
        field("Bộ đọc tiếng Việt", select(s.precision, [["auto", `Tự chọn theo máy (đang dùng ${app.precision === "int8" ? "bản nhẹ" : "bản đầy đủ"})`], ["int8", "Bản nhẹ, nhanh hơn"], ["fp32", "Bản đầy đủ"]], (precision) => void attempt(async () => {
          app.settings.precision = precision;
          await api.setSettings(app.settings);
          // The other version may still have to be downloaded.
          await refresh();
          paint();
          onengines();
        }))),
        meters),
      h("section", { class: "card" },
        h("h2", {}, "Giao diện"),
        segmented(savedTheme(), [["light", "Sáng"], ["dark", "Tối"], ["system", "Theo Windows"]], setTheme).el),
      h("section", { class: "card" },
        h("h2", {}, "Dữ liệu"),
        h("div", { class: "row between wrap" },
          h("p", { class: "muted" }, "Bản nháp từng đoạn giúp đọc lại một đoạn mà không làm lại cả bài. Xoá đi để lấy chỗ trống, tệp đã xuất vẫn còn."),
          button("Dọn bản nháp", "trash", () => void attempt(async () => {
            if (!(await confirmDialog("Dọn bản nháp", "Xoá bản nháp của các tác vụ đã xong? Muốn sửa một đoạn sau này, app sẽ đọc lại cả bài.", "Dọn"))) return;
            toast(`Đã giải phóng ${bytes(await api.cleanCache())}`);
          }))),
        h("small", { class: "muted" }, "Nơi lưu dữ liệu: ", h("code", {}, app.dataDir))),
      h("section", { class: "card" },
        h("h2", {}, "Giới thiệu"),
        h("p", {}, `Chicken TTS ${app.version}. Mọi xử lý diễn ra trên máy của bạn.`),
        h("small", { class: "muted" }, "Dùng VieNeu-TTS (Apache 2.0) và Pocket TTS của Kyutai (mã MIT, mô hình CC BY 4.0). Tệp xuất có ghi chú “AI-generated” trong thông tin tệp.")));
    void measure();
  }

  paint();
  return {
    el,
    show: () => {
      clearInterval(timer);
      paint();
      timer = window.setInterval(() => void measure().catch(() => clearInterval(timer)), 2000);
    },
    hide: () => clearInterval(timer),
  };
}

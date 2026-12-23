// The plain text and subtitle pages, and what every composing page shares.
import { open } from "@tauri-apps/plugin-dialog";
import { api, type Cue, type NewBlock, type NewTask } from "./api";
import { optionsPanel } from "./options";
import { subscribe, task, app } from "./state";
import { taskRow } from "./tasks";
import { attempt, button, details, duration, empty, h, num, select, times, toast } from "./ui";
import { offerPro } from "./upgrade";

const CHARS_PER_SECOND = 15;
const DOCUMENTS = [{ name: "Văn bản", extensions: ["txt", "md", "docx", "pdf"] }];

/** A warning for the free edition; the core has the last word. */
const tooLong = (seconds: number) => (!app.pro && seconds > app.freeSeconds ? ` · quá ${app.freeSeconds / 60} phút của bản miễn phí` : "");

export const estimate = (chars: number, speed: number) => duration(chars / CHARS_PER_SECOND / speed);

export function remember(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // A draft too big to keep must not stop the typing.
  }
}

export function recall<T>(key: string, fallback: T): T {
  try {
    return (JSON.parse(localStorage.getItem(key) ?? "null") as T | null) ?? fallback;
  } catch {
    return fallback;
  }
}

/** The newest tasks made on this page, so the result shows where it was asked for. */
export function results() {
  const ids: string[] = [];
  const el = h("section", { class: "card flush results", hidden: true });
  const paint = () => {
    const found = ids.map(task).filter((t) => t !== undefined);
    el.hidden = !found.length;
    el.replaceChildren(...found.slice(0, 4).map((t) => taskRow(t)));
  };
  subscribe((event) => {
    if ("task" in event) paint();
  });
  return {
    el,
    create: async (request: NewTask) => {
      let made: string[] = [];
      if (!(await attempt(async () => (made = await api.createTask(request))))) return false;
      ids.unshift(...made);
      paint();
      el.scrollIntoView({ block: "nearest" });
      if (made.length > 1) toast(`Đã thêm ${made.length} tệp vào hàng đợi`);
      return true;
    },
  };
}

const SOUNDS = ["cười", "thở dài", "hắng giọng", "suỵt"];

/** Puts a sound the voice makes at the cursor; `target` is the text being edited. */
export function soundPicker(target: () => HTMLTextAreaElement | null) {
  const el = select("", [["", "Chèn biểu cảm"], ...SOUNDS.map((s): [string, string] => [s, s[0].toUpperCase() + s.slice(1)])], (sound) => {
    const area = target();
    if (area && sound) insertAtCursor(area, `[${sound}] `);
    else if (sound) toast("Bấm vào chỗ cần chèn trong lời thoại trước", "error");
    el.value = "";
  });
  el.setAttribute("aria-label", "Chèn biểu cảm");
  return el;
}

function insertAtCursor(area: HTMLTextAreaElement, text: string) {
  area.focus();
  area.setRangeText(text, area.selectionStart, area.selectionEnd, "end");
  area.dispatchEvent(new Event("input"));
}

export async function openDocuments(): Promise<{ name: string; text: string }[]> {
  const paths = await open({ multiple: app.pro, filters: DOCUMENTS });
  return paths ? api.readDocuments([paths].flat()) : [];
}

export async function openFolder(): Promise<{ name: string; text: string }[]> {
  const folder = await open({ directory: true });
  if (!folder) return [];
  const paths = await api.listDocuments(folder);
  if (!paths.length) throw new Error("Thư mục không có tệp TXT, DOCX hoặc PDF");
  return api.readDocuments(paths);
}

// ---- plain text ----

const SAMPLE = "Chào mừng bạn đến với Adam TTS.\nỨng dụng đọc văn bản ngay trên máy của bạn, không gửi nội dung đi đâu cả.\n[nghỉ 0.6s] Mỗi dòng là một đoạn, có thể đọc lại riêng từng đoạn nếu chưa ưng ý.";

export function textPage() {
  const options = optionsPanel("text");
  const result = results();
  const title = h("input", { type: "text", placeholder: "Tên tệp (bỏ trống thì lấy câu đầu)", value: recall("text.title", ""), oninput: () => remember("text.title", title.value) });
  const count = h("span", { class: "muted tabular nowrap" });
  const unaccented = h("p", { class: "notice", hidden: true },
    "Nội dung có vẻ là tiếng Việt gõ không dấu, app dễ đọc sai. Nên thêm dấu, hoặc chọn Ngôn ngữ của bài: Tiếng Việt.");
  let looking = 0;
  /** Looks again a moment after typing stops. */
  const lookForMarks = () => {
    clearTimeout(looking);
    looking = window.setTimeout(async () => {
      const text = area.value.slice(0, 4000);
      const seen = text.trim() ? await api.detectLanguage(text).catch(() => null) : null;
      unaccented.hidden = !seen?.unaccented || app.settings.tuning.lang === "vi";
    }, 600);
  };
  const area = h("textarea", {
    class: "editor", placeholder: "Dán hoặc gõ nội dung vào đây…", spellcheck: false, "aria-label": "Nội dung cần đọc",
    oninput: () => {
      remember("text.body", area.value);
      paint();
      lookForMarks();
    },
    onkeydown: (e: KeyboardEvent) => {
      if (e.key === "Enter" && e.ctrlKey) void create();
    },
  });
  area.value = recall("text.body", "");
  lookForMarks();

  const go = button("Tạo giọng nói", "speak", () => void create(), "primary");
  const pause = select("", [["", "Chèn nghỉ"], ["0.3", "0,3 giây"], ["0.5", "0,5 giây"], ["1", "1 giây"], ["2", "2 giây"], ["3", "3 giây"]], (v) => {
    if (v) insertAtCursor(area, ` [nghỉ ${v}s] `);
    pause.value = "";
  });

  function paint() {
    const chars = area.value.length;
    const files = area.value.split("||").filter((p) => p.trim()).length;
    const long = tooLong(chars / CHARS_PER_SECOND / app.settings.speed);
    count.textContent = `${num(chars)} ký tự · khoảng ${estimate(chars, app.settings.speed)}${files > 1 ? ` · ${files} tệp` : ""}${long}`;
    go.disabled = !area.value.trim();
  }

  async function create() {
    if (!area.value.trim()) return;
    const o = options.value();
    const block: NewBlock = { text: area.value, voice: o.voice, speed: o.speed, pauseMs: o.tuning.paragraphPause };
    go.disabled = true;
    await result.create({ title: title.value, kind: "text", blocks: [block], tuning: o.tuning, englishVoice: o.englishVoice, format: o.format, subtitles: o.subtitles });
    paint();
  }

  const load = (read: () => Promise<{ name: string; text: string }[]>) => () => void attempt(async () => {
    const documents = await read();
    if (!documents.length) return;
    area.value = documents.map((d) => d.text.trim()).join("\n||\n");
    title.value = documents[0].name;
    remember("text.title", title.value);
    area.dispatchEvent(new Event("input"));
  });

  paint();
  const el = h("div", { class: "page" },
    h("header", { class: "page-head" }, h("h1", {}, "Tạo giọng nói")),
    h("div", { class: "split" },
      h("div", { class: "stack" },
        h("section", { class: "card editor-card" },
          h("div", { class: "row wrap tools" }, title,
            button("Mở tệp", "file", load(openDocuments)), button("Mở thư mục", "folder", app.pro ? load(openFolder) : () => offerPro("PRO_BATCH")), pause, soundPicker(() => area),
            button("Tách tệp", "plus", () => (app.pro ? insertAtCursor(area, "\n||\n") : offerPro("PRO_BATCH"))),
            details("Cách dùng", () => h("ul", {},
              h("li", {}, "Mỗi dòng là một đoạn và có thể đọc lại riêng."),
              app.pro && h("li", {}, "Dấu || tách nội dung thành nhiều tệp."),
              h("li", {}, "[nghỉ 0.5s] chèn khoảng lặng đúng 0,5 giây."),
              h("li", {}, "[cười], [thở dài], [hắng giọng] thêm tiếng thật vào giọng Việt. Giọng tiếng Anh bỏ qua."),
              h("li", {}, "Suỵt ở đầu câu thành tiếng hơi gió. Gõ suyyyt để kéo dài."),
              h("li", {}, "Ctrl + Enter để tạo nhanh."),
              h("li", {}, "Từ đọc chưa đúng: thêm vào Từ điển phát âm.")))),
          area,
          unaccented,
          h("div", { class: "row between" }, h("div", { class: "row" }, count, button("Văn bản mẫu", null, () => {
            area.value = SAMPLE;
            area.dispatchEvent(new Event("input"));
          }, "link"), button("Xoá hết", null, () => {
            area.value = "";
            area.dispatchEvent(new Event("input"));
          }, "link")), go)),
        result.el),
      options.el));
  return { el, show: () => area.focus(), useVoice: options.setVoice };
}

// ---- subtitles ----

const clock = (ms: number) => new Date(ms).toISOString().slice(11, 21).replace(".", ",");

export function srtPage() {
  const options = optionsPanel("srt");
  const result = results();
  let cues: Cue[] = [];
  let name = "";
  const list = h("div", { class: "cue-list" });
  const count = h("span", { class: "muted tabular nowrap" });
  const go = button("Lồng tiếng", "speak", () => void create(), "primary");

  function paint() {
    list.replaceChildren(...(cues.length ? cues.map((cue, i) => {
      const text = h("input", { type: "text", value: cue.text, "aria-label": `Câu lúc ${clock(cue.startMs)}`, oninput: () => {
        cue.text = text.value;
        tight();
      } });
      const row = h("div", { class: "cue" }, h("span", { class: "muted tabular" }, `${clock(cue.startMs)} → ${clock(cue.endMs)}`), text);
      // Likely too long for the time before the next line, even when sped up.
      const room = ((cues[i + 1]?.startMs ?? Infinity) - cue.startMs) / 1000;
      const tight = () => row.classList.toggle("tight", cue.text.length / CHARS_PER_SECOND / app.settings.maxFit > room);
      tight();
      return row;
    }) : [empty("srt", "Chưa có phụ đề", "Mở tệp SRT để lồng tiếng đúng mốc thời gian.", button("Mở tệp SRT", "file", () => void load()))]));
    const tight = list.querySelectorAll(".tight").length;
    count.textContent = cues.length ? `${cues.length} câu · dài ${duration((cues.at(-1)?.endMs ?? 0) / 1000)}${tight ? ` · ${tight} câu có thể quá dài` : ""}${tooLong((cues.at(-1)?.endMs ?? 0) / 1000)}` : "";
    go.disabled = !cues.length;
  }

  const load = () => attempt(async () => {
    const path = await open({ filters: [{ name: "Phụ đề", extensions: ["srt"] }] });
    if (!path) return;
    cues = await api.readSrt(path);
    name = path.split(/[\\/]/).pop()?.replace(/\.srt$/i, "") ?? "";
    paint();
  });

  async function create() {
    const o = options.value();
    const blocks = cues.map((c) => ({ text: c.text, voice: o.voice, speed: o.speed, pauseMs: 0, startMs: c.startMs, endMs: c.endMs }));
    go.disabled = true;
    await result.create({ title: name, kind: "srt", blocks, tuning: o.tuning, englishVoice: o.englishVoice, format: o.format, subtitles: o.subtitles });
    go.disabled = false;
  }

  paint();
  const el = h("div", { class: "page" },
    h("header", { class: "page-head" }, h("h1", {}, "Lồng tiếng từ SRT")),
    h("div", { class: "split" },
      h("div", { class: "stack" },
        h("section", { class: "card" },
          h("div", { class: "row tools" }, button("Mở tệp SRT", "file", () => void load()), count,
            details("Khớp thời gian", () => h("p", {}, `Mỗi câu bắt đầu đúng mốc trong SRT. Câu dài hơn khung giờ được đọc nhanh lên, tối đa ${times(app.settings.maxFit)} (đổi trong Cài đặt). Vẫn chưa vừa thì câu sau lùi lại và app báo số câu bị trễ.`))),
          list, h("div", { class: "row between" }, h("span", {}), go)),
        result.el),
      options.el));
  return { el };
}

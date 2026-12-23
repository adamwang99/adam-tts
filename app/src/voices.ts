// Voice cards, filters, and the picker used everywhere a voice is chosen.
import { api, errorText, type Voice, type Work } from "./api";
import { avatar, avatarButton } from "./avatars";
import { isPlaying, onPlayerChange, play } from "./player";
import { app, canRead, saveSettings, subscribe, usableVoices, voice, type Language } from "./state";
import { attempt, button, details, dialog, empty, h, icon, iconButton, segmented, select, toast } from "./ui";

const waiting = new Set<string>();
const repaint = new Set<() => void>();
const changed = () => repaint.forEach((paint) => paint());

export function listenForAuditions() {
  onPlayerChange(changed);
  subscribe((event) => {
    if (event.type === "audition" && waiting.delete(event.voice)) {
      void play(`voice:${event.voice}`, event.path, `Nghe thử: ${voice(event.voice)?.name ?? ""}`);
      changed();
    } else if (event.type === "auditionFailed") {
      waiting.delete(event.voice);
      toast(errorText(event.message), "error");
      changed();
    }
  });
}

export function audition(id: string) {
  if (waiting.has(id)) return;
  waiting.add(id);
  changed();
  void attempt(() => api.audition(id)).then((ok) => {
    if (ok) return;
    waiting.delete(id);
    changed();
  });
}

// "Tông" keeps the middle one apart from the central region, "Miền Trung".
const PITCH = { low: "Tông trầm", mid: "Tông trung", high: "Tông cao", "": "" } as const;
const TONE = { warm: "Ấm", bright: "Thanh", "": "" } as const;
const ACCENT = { england: "Anh", usa: "Mỹ", scotland: "Scotland", canada: "Canada", "": "" } as const;
const WORK: [Work, string][] = [["story", "Kể chuyện"], ["news", "Tin tức"], ["ads", "Quảng cáo"], ["blog", "Blogger"]];
/** Only the English engine is limited to one language. */
const languages = (v: Voice) => (v.kind === "english" ? "EN" : "EN/VI");
const GENDER = { male: "Nam", female: "Nữ", "": "" } as const;

/** Built-in descriptions read "gender · region · style"; only the style is new here. */
function styleOf(v: Voice): string {
  if (v.kind !== "trial") return v.description;
  const style = (v.description.split(" · ").pop() ?? "").replace("Phong cách ", "");
  return style.charAt(0).toUpperCase() + style.slice(1);
}

/** Pitch and tone as one phrase: "Tông trầm, ấm". */
const timbre = (v: Voice) => [PITCH[v.pitch], TONE[v.tone]].filter(Boolean).map((t, i) => (i ? t.toLowerCase() : t)).join(", ");

export const voiceLine = (v: Voice) =>
  [GENDER[v.gender], timbre(v), v.region && `Miền ${v.region}`, v.accent && `Giọng ${ACCENT[v.accent]}`, languages(v), styleOf(v)].filter(Boolean).join(" · ");

const voiceTitle = (v: Voice) =>
  [v.name, v.code, voiceLine(v), v.age && (v.kind === "english" ? `${v.age} tuổi khi thu` : `Khoảng ${v.age} tuổi`), ...WORK.filter(([w]) => v.uses.includes(w)).map(([, text]) => `Gợi ý: ${text}`)].filter(Boolean).join(" · ");

function auditionButton(id: string) {
  const name = waiting.has(id) ? "clock" : isPlaying(`voice:${id}`) ? "pause" : "play";
  return iconButton(waiting.has(id) ? "Đang đọc thử" : "Nghe thử", name, (e) => {
    e.stopPropagation();
    audition(id);
  }, waiting.has(id) ? "play waiting" : "play");
}

function starButton(id: string) {
  const on = app.settings.favorites.includes(id);
  return iconButton(on ? "Bỏ yêu thích" : "Yêu thích", "star", (e) => {
    e.stopPropagation();
    const favorites = on ? app.settings.favorites.filter((f) => f !== id) : [...app.settings.favorites, id];
    saveSettings({ favorites });
    changed();
  }, on ? "star on" : "star");
}

type Group = "all" | "favorite" | "clone" | "trial";

interface ListOptions {
  selected?: () => string;
  onpick?: (v: Voice) => void;
  actions?: (v: Voice) => HTMLElement[];
  only?: "english";
  /** Leaves out the voices that cannot read this language. */
  language?: Language;
}

const NO_FILTER = { work: "", gender: "", language: "", pitch: "", tone: "", region: "", accent: "" };
type Filter = keyof typeof NO_FILTER;

/** Height of a voice card with the gap below it, as in styles.css. */
const CARD_HEIGHT = 89;

/** The page numbers to offer, 0 standing for a gap: 1 … 4 5 6 … 17, or 1 2 3 … 17. */
function pageNumbers(current: number, last: number): number[] {
  const from = Math.max(1, Math.min(current - 1, last - 2));
  const near = [...new Set([1, from, from + 1, from + 2, last])].filter((n) => n <= last);
  return near.flatMap((n, i) => (i && n - near[i - 1] > 1 ? [0, n] : [n]));
}

/** A filterable grid of voices, in pages that fit the window. Call `paint` after the voices change. */
export function voiceList(options: ListOptions) {
  let group: Group = "all";
  /** First voice on the page, and how many fit; 0 until the grid is on screen. */
  let start = 0;
  let size = 0;
  let height = 0;
  const filter = { ...NO_FILTER };
  const language = options.language ?? null;
  /** For an English text: own voices first as always, then the native ones. */
  const rank = (v: Voice) => (language !== "en" || v.kind === "clone" ? 0 : v.kind === "english" ? 1 : 2);
  const all = () => usableVoices()
    .filter((v) => (!options.only || v.kind === options.only) && canRead(v, language))
    .sort((a, b) => rank(a) - rank(b));
  const grid = h("div", { class: "voice-grid" });
  const previous = iconButton("Trang trước", "previous", () => turn(-1));
  const next = iconButton("Trang sau", "next", () => turn(1));
  const numbers = h("span", {});
  const pages = h("div", { class: "voice-pages", role: "navigation", "aria-label": "Trang giọng" }, previous, numbers, next);
  const found = h("span", { class: "muted tabular" });
  const search = h("input", { type: "search", placeholder: "Tìm tên hoặc mã giọng", "aria-label": "Tìm giọng", oninput: () => refilter() });
  const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").replace(/đ/gi, "d").toLowerCase();

  const matches = (v: Voice) =>
    (!filter.work || v.uses.includes(filter.work as Work)) &&
    (!filter.gender || v.gender === filter.gender) &&
    (!filter.language || languages(v) === filter.language) &&
    (!filter.pitch || v.pitch === filter.pitch) &&
    (!filter.tone || v.tone === filter.tone) &&
    (!filter.region || v.region === filter.region) &&
    (!filter.accent || v.accent === filter.accent);

  function results() {
    const query = plain(search.value);
    return all().filter((v) =>
      (group === "all" || (group === "favorite" ? app.settings.favorites.includes(v.id) : v.kind === group)) &&
      matches(v) && plain(`${v.name} ${v.code} ${v.region} ${v.description}`).includes(query));
  }

  function refilter() {
    start = 0;
    paint();
  }

  function turn(by: number) {
    start = Math.max(0, start + by * (size || 12));
    paint();
    if (grid.getBoundingClientRect().top < 0) el.scrollIntoView();
  }

  /** Count the cards that fit without scrolling. The first card shown stays on the page. */
  function fit() {
    const body = el.closest<HTMLElement>(".dialog-body");
    const scroller = body ?? el.closest<HTMLElement>("main");
    if (!scroller || !grid.clientWidth) return;
    const top = grid.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop;
    // What is left after the page buttons and the padding. A dialog may grow
    // up to the window less its margins and title.
    const room = (body ? window.innerHeight - 176 : scroller.clientHeight - 110) - top;
    const columns = getComputedStyle(grid).gridTemplateColumns.split(" ").length;
    const rows = Math.max(3, Math.floor(room / CARD_HEIGHT));
    if (rows * columns === size) return;
    if (!size && options.selected) start = Math.max(0, results().findIndex((v) => v.id === options.selected?.()));
    size = rows * columns;
    height = rows * CARD_HEIGHT - 10;
    paint();
  }

  function paint() {
    const shown = results();
    const perPage = size || 12;
    const last = Math.max(1, Math.ceil(shown.length / perPage));
    const page = Math.min(last, Math.floor(start / perPage) + 1);
    start = (page - 1) * perPage;
    const focused = numbers.contains(document.activeElement);
    numbers.replaceChildren(...pageNumbers(page, last).map((n) => n
      ? h("button", { class: "page-number", type: "button", "aria-label": `Trang ${n}`, "aria-current": n === page && "page", onclick: () => turn(n - page) }, String(n))
      : h("span", { class: "muted" }, "…")));
    if (focused) numbers.querySelector<HTMLElement>("[aria-current]")?.focus();
    previous.disabled = page === 1;
    next.disabled = page === last;
    pages.hidden = last === 1;
    // A short last page keeps its height, so the buttons stay under the pointer.
    grid.style.minHeight = last > 1 ? `${height}px` : "";
    found.textContent = `${shown.length} giọng`;
    clear.hidden = Object.values(filter).every((value) => !value);
    grid.replaceChildren(...(shown.length ? shown.slice(start, start + perPage).map(card) : [all().length
      ? empty("voices", "Không có giọng phù hợp", "Đổi bộ lọc hoặc từ tìm kiếm.")
      : empty("voices", "Chưa có giọng nào", "Vào Clone giọng để thêm giọng của bạn.")]));
  }

  function card(v: Voice) {
    const selected = options.selected?.() === v.id;
    const pick = options.onpick && (() => options.onpick?.(v));
    return h("article", { class: `voice ${selected ? "selected" : ""} ${pick ? "pickable" : ""}`, title: voiceTitle(v), onclick: pick },
      pick ? avatar(v) : avatarButton(v),
      h("div", { class: "voice-text" },
        pick ? h("button", { class: "name", type: "button" }, v.name) : h("strong", {}, v.name),
        v.code && h("small", { class: "voice-code" }, v.code),
        h("small", { class: "voice-line" }, voiceLine(v))),
      h("div", { class: "voice-tools" }, options.actions?.(v), starButton(v.id), auditionButton(v.id)),
    );
  }

  const groups: [Group, string][] = [["all", "Tất cả"], ["favorite", "Yêu thích"], ["clone", "Của bạn"]];
  if (app.voices.some((v) => v.kind === "trial")) groups.push(["trial", "Dùng thử"]);

  /** A filter is offered only when some voice carries that label. */
  const pickers: HTMLSelectElement[] = [];
  function picker(key: Filter, label: string, choices: [string, string][], of: (v: Voice) => string) {
    const present = choices.filter(([value]) => all().some((v) => of(v) === value));
    if (!present.length) return null;
    const el = select("", [["", label], ...present], (value) => { filter[key] = value; refilter(); });
    el.setAttribute("aria-label", label);
    pickers.push(el);
    return el;
  }
  const work = segmented<string>("", [["", "Mọi việc"], ...WORK], (value) => { filter.work = value; refilter(); });
  const gender = segmented<string>("", [["", "Nam và nữ"], ["female", "Nữ"], ["male", "Nam"]], (value) => { filter.gender = value; refilter(); });
  const clear = button("Xoá lọc", "close", () => {
    Object.assign(filter, NO_FILTER);
    pickers.forEach((el) => (el.value = ""));
    work.set("");
    gender.set("");
    refilter();
  }, "link");
  const about = () => h("div", {},
    h("p", {}, "Tông trầm, trung, cao và âm sắc ấm, thanh: đo từ câu đọc của từng giọng, tông so trong nhóm nam hoặc nữ."),
    h("p", {}, "Gợi ý theo việc: máy chọn theo nhịp đọc, cao độ và âm sắc, rồi có người nghe duyệt."),
    h("p", {}, "Vùng giọng và tuổi: lấy từ nguồn giọng hoặc do người nghe đoán. Giọng chưa có thì để trống. Rê chuột lên giọng để xem tuổi."));

  const el = h("div", { class: "voice-list" },
    all().some((v) => v.uses.length) && h("div", { class: "row wrap" }, h("span", { class: "label" }, "Gợi ý cho"), work.el, details("Thông số giọng", about)),
    h("div", { class: "row wrap" },
      h("div", { class: "search" }, icon("search", 16), search),
      !options.only && segmented<Group>(group, groups, (g) => { group = g; refilter(); }).el,
      gender.el),
    h("div", { class: "row wrap voice-filters" },
      language !== "vi" && picker("language", "Mọi ngôn ngữ", [["EN/VI", "EN/VI"], ["EN", "Chỉ EN"]], languages),
      picker("pitch", "Mọi cao độ", [["low", PITCH.low], ["mid", PITCH.mid], ["high", PITCH.high]], (v) => v.pitch),
      picker("tone", "Mọi âm sắc", [["warm", TONE.warm], ["bright", TONE.bright]], (v) => v.tone),
      picker("region", "Mọi miền", [["Bắc", "Miền Bắc"], ["Trung", "Miền Trung"], ["Nam", "Miền Nam"]], (v) => v.region),
      picker("accent", "Vùng tiếng Anh", [["england", "Giọng Anh"], ["usa", "Giọng Mỹ"], ["scotland", "Giọng Scotland"], ["canada", "Giọng Canada"]], (v) => v.accent),
      found, clear),
    grid, pages);
  repaint.add(paint);
  paint();
  const watch = new ResizeObserver(fit);
  watch.observe(grid);
  window.addEventListener("resize", fit);
  const dispose = () => {
    repaint.delete(paint);
    watch.disconnect();
    window.removeEventListener("resize", fit);
  };
  return { el, paint, dispose };
}

const PICK_TITLE = { vi: "Chọn giọng đọc tiếng Việt", en: "Chọn giọng đọc tiếng Anh" };

export function pickVoice(selected: string, onpick: (id: string) => void, only?: "english", language: Language = null) {
  const list = voiceList({
    only,
    language,
    selected: () => selected,
    onpick: (v) => {
      d.close();
      onpick(v.id);
    },
  });
  const d = dialog(language ? PICK_TITLE[language] : "Chọn giọng", list.el, { wide: true, onclose: list.dispose });
}

/** A button that shows the chosen voice and opens the picker, for the language `language` gives. */
export function voiceButton(value: string, onchange: (id: string) => void, compact = false, language: () => Language = () => null) {
  let current = value;
  const el = h("button", { class: `voice-button ${compact ? "compact" : ""}`, type: "button", onclick: () => pickVoice(current, (id) => { set(id); onchange(id); }, undefined, language()) });
  function set(id: string) {
    current = id;
    const v = voice(id);
    el.replaceChildren(avatar(v), h("span", { class: "voice-text" }, h("strong", {}, v?.name ?? "Chọn giọng"), !compact && v && h("small", {}, voiceLine(v))), icon("down", 16));
  }
  set(value);
  return { el, set, get: () => current };
}

// Voice cards, filters, and the picker used everywhere a voice is chosen.
import { api, errorText, type Voice } from "./api";
import { avatar, avatarButton } from "./avatars";
import { isPlaying, onPlayerChange, play } from "./player";
import { app, saveSettings, subscribe, usableVoices, voice } from "./state";
import { attempt, dialog, empty, h, icon, iconButton, segmented, toast } from "./ui";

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

const KIND = { clone: "Giọng của bạn", trial: "Dùng thử", english: "Tiếng Anh" } as const;
const GENDER = { male: "Nam", female: "Nữ", "": "" } as const;

/** Built-in descriptions read "gender · region · style"; only the style is new here. */
function styleOf(v: Voice): string {
  if (v.kind !== "trial") return v.description;
  const style = (v.description.split(" · ").pop() ?? "").replace("Phong cách ", "");
  return style.charAt(0).toUpperCase() + style.slice(1);
}

export const voiceLine = (v: Voice) =>
  [GENDER[v.gender], v.region && `Miền ${v.region}`, v.kind === "english" ? "Tiếng Anh" : styleOf(v)].filter(Boolean).join(" · ");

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

type Group = "all" | "favorite" | "clone" | "trial" | "english";

interface ListOptions {
  selected?: () => string;
  onpick?: (v: Voice) => void;
  actions?: (v: Voice) => HTMLElement[];
  only?: "english";
}

/** A filterable grid of voices. Call `paint` after the voices change. */
export function voiceList(options: ListOptions) {
  let group: Group = options.only ?? "all";
  let gender: "all" | "female" | "male" = "all";
  const grid = h("div", { class: "voice-grid" });
  const search = h("input", { type: "search", placeholder: "Tìm giọng", "aria-label": "Tìm giọng", oninput: () => paint() });
  const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").replace(/đ/gi, "d").toLowerCase();

  function paint() {
    const query = plain(search.value);
    const shown = usableVoices().filter((v) =>
      (group === "all" || (group === "favorite" ? app.settings.favorites.includes(v.id) : v.kind === group)) &&
      (gender === "all" || v.gender === gender) &&
      plain(`${v.name} ${v.region} ${v.description}`).includes(query));
    grid.replaceChildren(...(shown.length ? shown.map(card) : [usableVoices().length
      ? empty("voices", "Không có giọng phù hợp", "Đổi bộ lọc hoặc từ tìm kiếm.")
      : empty("voices", "Chưa có giọng nào", "Vào Clone giọng để thêm giọng của bạn.")]));
  }

  function card(v: Voice) {
    const selected = options.selected?.() === v.id;
    const pick = options.onpick && (() => options.onpick?.(v));
    return h("article", { class: `voice ${selected ? "selected" : ""} ${pick ? "pickable" : ""}`, onclick: pick },
      pick ? avatar(v) : avatarButton(v),
      h("div", { class: "voice-text" },
        pick ? h("button", { class: "name", type: "button" }, v.name) : h("strong", { title: v.name }, v.name),
        h("small", {}, voiceLine(v) || KIND[v.kind])),
      h("div", { class: "voice-tools" }, options.actions?.(v), starButton(v.id), auditionButton(v.id)),
    );
  }

  const groups: [Group, string][] = [["all", "Tất cả"], ["favorite", "Yêu thích"], ["clone", "Của bạn"]];
  if (app.voices.some((v) => v.kind === "trial")) groups.push(["trial", "Tiếng Việt"]);
  groups.push(["english", "Tiếng Anh"]);
  const el = h("div", { class: "voice-list" },
    h("div", { class: "row wrap" },
      h("div", { class: "search" }, icon("search", 16), search),
      !options.only && segmented<Group>(group, groups, (g) => { group = g; paint(); }).el,
      segmented(gender, [["all", "Nam và nữ"], ["female", "Nữ"], ["male", "Nam"]], (g) => { gender = g; paint(); }).el),
    grid);
  repaint.add(paint);
  paint();
  return { el, paint, dispose: () => repaint.delete(paint) };
}

export function pickVoice(selected: string, onpick: (id: string) => void, only?: "english") {
  const list = voiceList({
    only,
    selected: () => selected,
    onpick: (v) => {
      d.close();
      onpick(v.id);
    },
  });
  const d = dialog("Chọn giọng", list.el, { wide: true, onclose: list.dispose });
}

/** A button that shows the chosen voice and opens the picker. */
export function voiceButton(value: string, onchange: (id: string) => void, compact = false) {
  let current = value;
  const el = h("button", { class: `voice-button ${compact ? "compact" : ""}`, type: "button", onclick: () => pickVoice(current, (id) => { set(id); onchange(id); }) });
  function set(id: string) {
    current = id;
    const v = voice(id);
    el.replaceChildren(avatar(v), h("span", { class: "voice-text" }, h("strong", {}, v?.name ?? "Chọn giọng"), !compact && v && h("small", {}, voiceLine(v))), icon("down", 16));
  }
  set(value);
  return { el, set, get: () => current };
}

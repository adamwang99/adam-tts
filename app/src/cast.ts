// Characters of scripts: who they are, which voice they have, how they feel.
import type { Character, Emotion, NewBlock, ScriptLine } from "./api";
import { avatar } from "./avatars";
import type { Options } from "./options";
import { app, saveSettings, usableVoices, voice } from "./state";
import { button, dialog, field, h, select, slider, times, toast } from "./ui";
import { voiceButton } from "./voices";

/** The moods; `ready` ones work with every voice, the rest wait for the emotion reader. */
const EMOTIONS: { id: Emotion; label: string; ready: boolean }[] = [
  { id: "slow", label: "Chậm rãi", ready: true },
  { id: "whisper", label: "Nói thầm", ready: true },
  { id: "happy", label: "Vui", ready: false },
  { id: "excited", label: "Hào hứng", ready: false },
  { id: "angry", label: "Giận dữ", ready: false },
  { id: "tired", label: "Mệt nhọc", ready: false },
  { id: "breathless", label: "Hổn hển", ready: false },
  { id: "afraid", label: "Lo sợ", ready: false },
];

/** Lines without a character are read by the voice chosen in the options. */
export const NARRATOR = "Dẫn chuyện";

export interface Line {
  text: string;
  /** A character's name, or "" for the narrator. */
  who: string;
  emotion: Emotion | null;
}

const key = (name: string) => name.trim().toLowerCase().normalize("NFC");

export const emotionLabel = (id: Emotion | null) => EMOTIONS.find((e) => e.id === id)?.label.toLowerCase() ?? "";
export const isReady = (id: Emotion | null) => !id || (EMOTIONS.find((e) => e.id === id)?.ready ?? false);

export function emotionSelect(value: Emotion | null, onchange: (value: Emotion | null) => void) {
  const el = select<Emotion | "">(value ?? "", [["", "Giọng thường"],
    ...EMOTIONS.map((e): [Emotion, string] => [e.id, e.ready ? e.label : `${e.label} (cần bộ đọc biểu cảm)`])],
    (v) => onchange(v || null));
  el.setAttribute("aria-label", "Biểu cảm");
  // Kept when it came from a script, so the script survives until the reader is there.
  for (const option of el.options) option.disabled = !isReady((option.value || null) as Emotion | null);
  return el;
}

export function character(name: string): Character | undefined {
  return app.settings.cast.find((c) => key(c.name) === key(name));
}

const saveCast = (cast: Character[]) => saveSettings({ cast });

/** Give every new name a voice nobody else in this script has yet. */
export function ensureCast(names: string[], narrator: string) {
  const wanted = [...new Map(names.filter((n) => n && key(n) !== key(NARRATOR)).map((n) => [key(n), n])).values()];
  const taken = new Set([narrator, ...wanted.map((n) => character(n)?.voice).filter((v) => v !== undefined)]);
  const pool = usableVoices().filter((v) => v.kind !== "english").map((v) => v.id);
  const cast = [...app.settings.cast];
  let added = 0;
  for (const name of wanted) {
    const at = cast.findIndex((c) => key(c.name) === key(name));
    if (at >= 0 && voice(cast[at].voice)) continue;
    const id = pool.find((v) => !taken.has(v)) ?? pool[added % Math.max(1, pool.length)] ?? narrator;
    taken.add(id);
    // A remembered voice may have been deleted from the library since.
    if (at >= 0) cast[at] = { ...cast[at], voice: id };
    else cast.push({ name, voice: id, speed: 1 });
    added++;
  }
  if (added) saveCast(cast);
  return added;
}

export function fromScript(lines: ScriptLine[]): Line[] {
  return lines.map((l) => {
    const narrator = !l.name || key(l.name) === key(NARRATOR);
    return { text: l.text, who: narrator ? "" : (character(l.name ?? "")?.name ?? l.name ?? ""), emotion: l.emotion };
  });
}

/** Tell the user about moods in a script that the app does not know. */
export function reportUnknown(lines: ScriptLine[]) {
  const unknown = [...new Set(lines.map((l) => l.unknown).filter((u) => u !== null))];
  if (unknown.length) toast(`Chưa có biểu cảm “${unknown.slice(0, 3).join("”, “")}”, các câu đó đọc giọng thường`, "error");
}

/** The script as text, in the form the app reads back. */
export function toScript(lines: Line[]): string {
  return lines.map((l) => {
    const mood = l.emotion ? ` (${emotionLabel(l.emotion)})` : "";
    return `@${l.who || NARRATOR}${mood}: ${l.text.replace(/\s*\n\s*/g, " ").trim()}`;
  }).join("\n");
}

export function toBlocks(lines: Line[], options: Options, narrator = options.voice): NewBlock[] {
  return lines.filter((l) => l.text.trim()).map((l) => {
    const who = l.who ? character(l.who) : undefined;
    const speed = Math.min(2, Math.max(0.5, options.speed * (who?.speed ?? 1)));
    return { text: l.text, voice: who?.voice ?? narrator, speed, speaker: l.who, emotion: l.emotion, pauseMs: options.tuning.paragraphPause };
  });
}

export function characterChip(c: Character, onclick: () => void) {
  return h("button", { class: "character", type: "button", title: `Đổi giọng của ${c.name}`, onclick },
    avatar(voice(c.voice)), h("span", { class: "voice-text" }, h("strong", {}, c.name), h("small", {}, voice(c.voice)?.name ?? "Chọn giọng")));
}

/** Add a character, or change one. `onsave` gets the old name (if any) and the new one, "" when forgotten. */
export function editCharacter(current: Character | null, suggested: string, onsave: (before: string, after: string) => void) {
  const draft = { name: current?.name ?? "", voice: current?.voice ?? suggested, speed: current?.speed ?? 1 };
  const name = h("input", { type: "text", maxLength: 30, placeholder: "Ví dụ: Lan", value: draft.name });
  const finish = () => {
    const clean = name.value.replace(/\s+/g, " ").trim();
    if (!clean || /[:：()[\]@]/.test(clean) || key(clean) === key(NARRATOR)) {
      toast("Tên nhân vật chưa dùng được. Tên không có dấu hai chấm, ngoặc hoặc @", "error");
      return;
    }
    if (character(clean) && key(clean) !== key(draft.name)) {
      toast(`Đã có nhân vật ${clean}`, "error");
      return;
    }
    const saved = { name: clean, voice: draft.voice, speed: draft.speed };
    const at = app.settings.cast.findIndex((c) => key(c.name) === key(draft.name));
    saveCast(at >= 0 ? app.settings.cast.map((c, i) => (i === at ? saved : c)) : [...app.settings.cast, saved]);
    d.close();
    onsave(draft.name, clean);
  };
  name.addEventListener("keydown", (e) => e.key === "Enter" && finish());
  const d = dialog(current ? `Nhân vật ${current.name}` : "Thêm nhân vật", [
    field("Tên trong kịch bản", name),
    h("div", { class: "field" }, h("span", { class: "label" }, "Giọng"), voiceButton(draft.voice, (id) => (draft.voice = id)).el),
    slider("Tốc độ riêng", { min: 0.5, max: 2, step: 0.05, value: draft.speed, show: times }, (v) => (draft.speed = v)).el,
    h("div", { class: "actions" },
      current && button("Quên nhân vật này", "trash", () => {
        saveCast(app.settings.cast.filter((c) => key(c.name) !== key(current.name)));
        d.close();
        onsave(current.name, "");
      }),
      button("Lưu", "check", finish, "primary")),
  ]);
  if (!current) name.focus();
}

export const sameName = (a: string, b: string) => key(a) === key(b);

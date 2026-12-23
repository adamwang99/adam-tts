// The reading options shared by the text, script and subtitle pages.
import type { Format, Tuning } from "./api";
import { app, canRead, defaultVoice, saveSettings, usableVoices, voice, type Language } from "./state";
import { field, h, select, secondsText, segmented, slider, times, toast, toggle } from "./ui";
import { pickVoice, voiceButton } from "./voices";

type Preset = "steady" | "balanced" | "lively";
const PRESETS: Record<Preset, number> = { steady: 0.6, balanced: 0.8, lively: 1 };

const LABELS = { text: "Giọng đọc", srt: "Giọng đọc", script: "Giọng dẫn chuyện", batch: "Giọng cho dòng mới" };

export interface Options {
  voice: string;
  englishVoice: string | null;
  speed: number;
  tuning: Tuning;
  format: Format;
  subtitles: boolean;
}

const language = (): Language => app.settings.tuning.lang ?? null;
/** Every panel follows the one language setting. */
const followers = new Set<() => void>();
/** The voice to go back to when an English one cannot read the text. */
let lastForBoth = "";

function setLanguage(lang: Language) {
  if (lang === "vi" && !app.vietnamese.installed) {
    toast("Chưa cài bộ giọng tiếng Việt. Vào Cài đặt để tải", "error");
    lang = null;
  }
  saveSettings({ tuning: { ...app.settings.tuning, lang } });
  followers.forEach((follow) => follow());
}

function voiceForBoth(): string {
  const able = usableVoices().filter((v) => canRead(v, "vi"));
  return (able.find((v) => v.id === lastForBoth) ?? able.find((v) => app.settings.favorites.includes(v.id)) ?? able[0])?.id ?? "";
}

export function optionsPanel(kind: "text" | "script" | "srt" | "batch") {
  const s = app.settings;
  const tune = (change: Partial<Tuning>) => saveSettings({ tuning: { ...app.settings.tuning, ...change } });

  let english: string | null = null;
  const englishHolder = h("div", {});
  function paintEnglish() {
    const reading = voice(main.get())?.kind === "english";
    // With the language chosen there are no English sentences to tell apart.
    englishHolder.hidden = reading || language() !== null || !app.english.installed;
    const on = english !== null;
    englishHolder.replaceChildren(
      toggle("Câu tiếng Anh dùng giọng bản xứ", on, (checked) => {
        if (!checked) {
          english = null;
          paintEnglish();
          return;
        }
        const first = app.voices.find((v) => v.kind === "english" && v.gender === voice(main.get())?.gender);
        english = (first ?? app.voices.find((v) => v.kind === "english"))?.id ?? null;
        paintEnglish();
        if (english) pickVoice(english, (id) => { english = id; paintEnglish(); }, "english");
      }),
      ...(on ? [voiceButton(english ?? "", (id) => (english = id), true).el] : []));
  }

  function use(id: string) {
    saveSettings({ lastVoice: id });
    if (voice(id)?.kind !== "english") lastForBoth = id;
    paintEnglish();
  }
  const main = voiceButton(defaultVoice(), use, false, language);
  if (voice(main.get())?.kind !== "english") lastForBoth = main.get();
  paintEnglish();

  const languages = segmented<"auto" | "vi" | "en">(language() ?? "auto", [["auto", "Tự nhận"], ["vi", "Tiếng Việt"], ["en", "Tiếng Anh"]],
    (lang) => setLanguage(lang === "auto" ? null : lang));
  followers.add(() => {
    languages.set(language() ?? "auto");
    const v = voice(main.get());
    if (v && !canRead(v, language())) {
      const id = voiceForBoth();
      main.set(id);
      use(id);
      toast(`${v.name} chỉ đọc tiếng Anh, đã đổi sang ${voice(id)?.name}`);
    }
    paintEnglish();
  });

  const preset = (Object.keys(PRESETS) as Preset[]).find((p) => PRESETS[p] === s.tuning.temperature) ?? "balanced";
  const speed = slider("Tốc độ", { min: 0.5, max: 2, step: 0.05, value: s.speed, show: times },
    (v) => saveSettings({ speed: v }));

  const el = h("aside", { class: "card options" },
    h("div", { class: "field" }, h("span", { class: "label" }, "Ngôn ngữ của bài"), languages.el),
    h("div", { class: "field" }, h("span", { class: "label" }, LABELS[kind]), main.el),
    englishHolder,
    speed.el,
    h("div", { class: "field" }, h("span", { class: "label" }, "Cách đọc"),
      segmented<Preset>(preset, [["steady", "Ổn định"], ["balanced", "Tối ưu"], ["lively", "Biểu cảm"]],
        (p) => tune({ temperature: PRESETS[p] })).el),
    slider("Nghỉ giữa câu", { min: 0, max: 1000, step: 20, value: s.tuning.sentencePause, show: secondsText },
      (v) => tune({ sentencePause: v })).el,
    kind !== "srt" && slider(kind === "script" ? "Nghỉ giữa khối" : "Nghỉ giữa đoạn",
      { min: 0, max: 2000, step: 50, value: s.tuning.paragraphPause, show: secondsText },
      (v) => tune({ paragraphPause: v })).el,
    field("Định dạng", select<Format>(s.format, [["mp3", "MP3, nhẹ"], ["wav", "WAV, gốc"], ["m4a", "M4A (AAC)"]],
      (format) => saveSettings({ format }))),
    toggle("Kèm phụ đề SRT", s.subtitles, (subtitles) => saveSettings({ subtitles })),
  );

  return {
    el,
    value: (): Options => ({
      voice: main.get(),
      englishVoice: voice(main.get())?.kind === "english" || language() !== null ? null : english,
      speed: app.settings.speed,
      tuning: { ...app.settings.tuning },
      format: app.settings.format,
      subtitles: app.settings.subtitles,
    }),
    setVoice: (id: string) => {
      const v = voice(id);
      main.set(id);
      use(id);
      // Picked in the library, so the voice wins over the language.
      if (v && !canRead(v, language())) {
        setLanguage("en");
        toast(`${v.name} chỉ đọc tiếng Anh, đã chuyển Ngôn ngữ của bài sang Tiếng Anh`);
      }
    },
  };
}

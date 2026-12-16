// The reading options shared by the text, script and subtitle pages.
import type { Format, Tuning } from "./api";
import { app, defaultVoice, saveSettings, voice } from "./state";
import { field, h, select, secondsText, segmented, slider, times, toggle } from "./ui";
import { pickVoice, voiceButton } from "./voices";

type Preset = "steady" | "balanced" | "lively";
const PRESETS: Record<Preset, number> = { steady: 0.6, balanced: 0.8, lively: 1 };

const LABELS = { text: "Giọng đọc", srt: "Giọng đọc", script: "Giọng dẫn chuyện" };

export interface Options {
  voice: string;
  englishVoice: string | null;
  speed: number;
  tuning: Tuning;
  format: Format;
  subtitles: boolean;
}

export function optionsPanel(kind: "text" | "script" | "srt") {
  const s = app.settings;
  const tune = (change: Partial<Tuning>) => saveSettings({ tuning: { ...app.settings.tuning, ...change } });

  let english: string | null = null;
  const englishHolder = h("div", {});
  function paintEnglish() {
    const reading = voice(main.get())?.kind === "english";
    englishHolder.hidden = reading || !app.english.installed;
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

  const main = voiceButton(defaultVoice(), (id) => {
    saveSettings({ lastVoice: id });
    paintEnglish();
  });
  paintEnglish();

  const preset = (Object.keys(PRESETS) as Preset[]).find((p) => PRESETS[p] === s.tuning.temperature) ?? "balanced";
  const speed = slider("Tốc độ", { min: 0.5, max: 2, step: 0.05, value: s.speed, show: times },
    (v) => saveSettings({ speed: v }));

  const el = h("aside", { class: "card options" },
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
      englishVoice: voice(main.get())?.kind === "english" ? null : english,
      speed: app.settings.speed,
      tuning: { ...app.settings.tuning },
      format: app.settings.format,
      subtitles: app.settings.subtitles,
    }),
    setVoice: (id: string) => {
      main.set(id);
      saveSettings({ lastVoice: id });
      paintEnglish();
    },
  };
}

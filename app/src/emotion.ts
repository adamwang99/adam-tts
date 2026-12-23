// The moods a line can be read in.
import type { Emotion } from "./api";
import { select } from "./ui";

/** `ready` moods work with every voice, the rest wait for the emotion reader. */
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

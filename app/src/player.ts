// The one audio player, docked at the bottom of the window.
import { api, audioUrl } from "./api";
import { duration, h, icon, iconButton, toast } from "./ui";

const BINS = 220;

const audio = new Audio();
const canvas = h("canvas", { class: "wave", onclick: (e: MouseEvent) => {
  if (audio.duration) audio.currentTime = (e.offsetX / canvas.clientWidth) * audio.duration;
} });
const title = h("strong", {});
const clock = h("span", { class: "muted tabular" });
const playButton = h("button", { class: "round", type: "button", "aria-label": "Phát hoặc dừng", onclick: () => toggle() });
const speeds = [1, 1.25, 1.5, 2, 0.75];
const speedButton = h("button", { class: "chip", type: "button", title: "Tốc độ nghe", onclick: () => {
  audio.playbackRate = speeds[(speeds.indexOf(audio.playbackRate) + 1) % speeds.length];
  speedButton.textContent = `${audio.playbackRate}×`;
} }, "1×");

export const playerBar = h("footer", { class: "player", hidden: true },
  playButton, h("div", { class: "player-title" }, title, clock), canvas, speedButton,
  iconButton("Đóng trình phát", "close", () => stop()));

let peaks: number[] = [];
let current = "";
const listeners = new Set<() => void>();

/** Called whenever what is playing changes. */
export const onPlayerChange = (listener: () => void) => listeners.add(listener);
export const isPlaying = (key: string) => current === key && !audio.paused;

function changed() {
  playButton.replaceChildren(icon(audio.paused ? "play" : "pause", 20));
  for (const listener of listeners) listener();
}

function draw() {
  const scale = devicePixelRatio || 1;
  const [width, height] = [canvas.clientWidth, canvas.clientHeight];
  if (!width) return;
  canvas.width = width * scale;
  canvas.height = height * scale;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.scale(scale, scale);
  const style = getComputedStyle(canvas);
  const played = audio.duration ? audio.currentTime / audio.duration : 0;
  const step = width / Math.max(peaks.length, 1);
  const top = Math.max(...peaks, 0.01);
  peaks.forEach((peak, i) => {
    const size = Math.max(2, (peak / top) * (height - 4));
    ctx.fillStyle = style.getPropertyValue(i / peaks.length < played ? "--wave-on" : "--wave-off");
    ctx.beginPath();
    ctx.roundRect(i * step, (height - size) / 2, Math.max(1.5, step - 1.5), size, 1.5);
    ctx.fill();
  });
}

function tick() {
  clock.textContent = `${duration(audio.currentTime)} / ${duration(audio.duration || 0)}`;
  draw();
  if (!audio.paused) requestAnimationFrame(tick);
}

function toggle() {
  if (audio.paused) void audio.play();
  else audio.pause();
}

export function stop() {
  audio.pause();
  current = "";
  playerBar.hidden = true;
  changed();
}

/** Play a file, or pause it when it is the one playing. `key` names it across rewrites. */
export async function play(key: string, path: string, name: string, version = 0) {
  if (current === key) {
    toggle();
    return;
  }
  audio.pause();
  current = key;
  title.textContent = name;
  peaks = [];
  playerBar.hidden = false;
  const rate = audio.playbackRate;
  audio.src = audioUrl(path, version);
  audio.playbackRate = rate;
  // The shape is decoration; playback works without it.
  api.waveform(path, BINS).then((p) => {
    if (current === key) {
      peaks = p;
      draw();
    }
  }, () => {});
  try {
    await audio.play();
  } catch (error) {
    // Switching files quickly aborts the earlier play, which is fine.
    if (error instanceof DOMException && error.name === "AbortError") return;
    toast("Không mở được tệp âm thanh. Tệp có thể đã bị xoá hoặc chuyển chỗ", "error");
    stop();
  }
}

audio.addEventListener("play", () => { changed(); tick(); });
audio.addEventListener("pause", changed);
audio.addEventListener("ended", changed);
audio.addEventListener("loadedmetadata", tick);
audio.addEventListener("seeked", tick);
addEventListener("resize", draw);

/** A play button that follows the player's state. */
export function playControl(key: () => string, start: () => void | Promise<void>, label = "Nghe") {
  const el = iconButton(label, "play", () => void start(), "play");
  const sync = () => {
    if (!el.isConnected && el.dataset.seen) {
      listeners.delete(sync);
      return;
    }
    el.dataset.seen = "1";
    el.replaceChildren(icon(isPlaying(key()) ? "pause" : "play"));
  };
  listeners.add(sync);
  return el;
}

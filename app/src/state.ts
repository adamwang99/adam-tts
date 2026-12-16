// Shared state, kept in step with the Rust side through its events.
import { api, onStudioEvent, type Boot, type StudioEvent, type Task, type Voice } from "./api";
import { attempt } from "./ui";

export let app: Boot;

export interface Progress {
  done: number;
  total: number;
}

/** Live progress by task; a missing total means the models are loading. */
export const progress = new Map<string, Progress | "loading">();

type Listener = (event: StudioEvent) => void;
const listeners = new Set<Listener>();

export function subscribe(listener: Listener) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export async function start() {
  app = await api.boot();
  await onStudioEvent((event) => {
    apply(event);
    for (const listener of [...listeners]) listener(event);
  });
}

export async function refresh() {
  app = await api.boot();
}

function apply(event: StudioEvent) {
  switch (event.type) {
    case "task": {
      const at = app.tasks.findIndex((t) => t.id === event.task.id);
      if (at >= 0) app.tasks[at] = event.task;
      else app.tasks.unshift(event.task);
      if (event.task.status !== "running") progress.delete(event.task.id);
      break;
    }
    case "loading":
      progress.set(event.task, "loading");
      break;
    case "progress":
      progress.set(event.task, { done: event.done, total: event.total });
      break;
    case "cloned":
      app.voices.unshift(event.voice);
      break;
  }
}

export const task = (id: string): Task | undefined => app.tasks.find((t) => t.id === id);
export const voice = (id: string): Voice | undefined => app.voices.find((v) => v.id === id);

let saving: number | undefined;

/** Change settings now and write them shortly after, so dragging a slider saves once. */
export function saveSettings(change: Partial<Boot["settings"]>) {
  Object.assign(app.settings, change);
  clearTimeout(saving);
  saving = window.setTimeout(() => void attempt(() => api.setSettings(app.settings)), 250);
}

export function usableVoices(): Voice[] {
  return app.voices.filter((v) => (v.kind === "english" ? app.english.installed : app.vietnamese.installed));
}

/** The voice used last, or a sensible first one. */
export function defaultVoice(): string {
  const usable = usableVoices();
  return (usable.find((v) => v.id === app.settings.lastVoice) ?? usable.find((v) => v.kind !== "english") ?? usable[0])?.id ?? "";
}

export const isActive = (t: Task) => t.status === "queued" || t.status === "running";

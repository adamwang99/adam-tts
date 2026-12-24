// Task rows, the task editor, and the page that lists them.
import { save } from "@tauri-apps/plugin-dialog";
import { api, errorText, type Status, type Task, type TaskKind } from "./api";
import { emotionSelect } from "./emotion";
import { play, playControl } from "./player";
import { app, isActive, progress, subscribe, task } from "./state";
import {
  attempt, button, confirmDialog, dialog, duration, empty, h, icon, iconButton, num, segmented, slider, times, toast, when,
  type IconName,
} from "./ui";
import { offerPro } from "./upgrade";
import { voiceButton } from "./voices";

const STATUS: Record<Status, string> = {
  queued: "Đang chờ", running: "Đang đọc", done: "Xong", failed: "Lỗi", cancelled: "Đã dừng",
};
const KIND_ICON: Record<TaskKind, IconName> = { text: "speak", script: "script", srt: "srt" };

export function playTask(t: Task) {
  const version = t.blocks.reduce((sum, b) => sum + b.take, 0);
  if (t.output) void play(`task:${t.id}:${version}`, t.output, t.title, version);
}

const taskKey = (t: Task) => `task:${t.id}:${t.blocks.reduce((sum, b) => sum + b.take, 0)}`;

function statusText(t: Task): string {
  const live = progress.get(t.id);
  if (t.status === "running") {
    if (live === "loading") return "Đang nạp giọng";
    return live ? `Đang đọc ${num((live.done / live.total) * 100)}%` : "Đang đọc";
  }
  return STATUS[t.status];
}

export const statusBadge = (t: Task) =>
  h("span", { class: `badge ${t.status}`, title: t.error ? errorText(t.error) : undefined }, statusText(t));

/** What can be done with a task in its current state. */
export function taskTools(t: Task, compact = false): HTMLElement[] {
  const tools: HTMLElement[] = [];
  if (t.status === "done") tools.push(playControl(() => taskKey(t), () => playTask(t)));
  if (isActive(t)) tools.push(iconButton("Dừng", "stop", () => void attempt(() => api.cancelTask(t.id))));
  if (t.status === "failed" || t.status === "cancelled") {
    tools.push(iconButton("Chạy tiếp", "redo", () => void attempt(() => api.resumeTask(t.id))));
  }
  if (!compact) {
    if (t.status === "done") tools.push(iconButton("Mở thư mục", "folder", () => void attempt(() => api.reveal(t.output))));
    if (!isActive(t)) tools.push(iconButton("Sửa từng đoạn", "edit", () => openTask(t.id)));
  }
  return tools;
}

export function taskRow(t: Task, options: { compact?: boolean; check?: HTMLElement } = {}) {
  const live = progress.get(t.id);
  const percent = live && live !== "loading" ? (live.done / live.total) * 100 : 0;
  const facts = t.status === "done"
    ? `${duration(t.seconds)} · ${num(t.chars)} ký tự · ${when(t.createdAt)}`
    : `${num(t.chars)} ký tự · ${when(t.createdAt)}`;
  return h("article", { class: `task ${t.status}` },
    options.check,
    h("span", { class: "task-icon" }, icon(KIND_ICON[t.kind])),
    h("button", { class: "task-text", type: "button", title: t.title, onclick: () => openTask(t.id) },
      h("strong", {}, t.title), h("small", {}, facts)),
    statusBadge(t),
    h("div", { class: "row" }, taskTools(t, options.compact)),
    isActive(t) && h("div", { class: "bar" }, h("i", { style: `width:${percent}%` })));
}

/** Read single paragraphs again, with other words, voice or speed. */
export function openTask(id: string) {
  const first = task(id);
  if (!first) return;

  const head = h("div", {});
  const rows = first.blocks.map((block, index) => {
    const text = h("textarea", { rows: Math.min(6, Math.ceil(block.text.length / 90) + 1), "aria-label": `Đoạn ${index + 1}` }, block.text);
    const voice = voiceButton(block.voice, () => {}, true);
    let speed = block.speed;
    let emotion = block.emotion ?? null;
    const mood = emotionSelect(emotion, (e) => (emotion = e));
    const speedSlider = slider("Tốc độ", { min: 0.5, max: 2, step: 0.05, value: speed, show: times }, (v) => (speed = v));
    const listen = playControl(() => `block:${id}:${index}:${task(id)?.blocks[index]?.take}`, async () => {
      const take = task(id)?.blocks[index]?.take ?? 0;
      await play(`block:${id}:${index}:${take}`, await api.blockPath(id, index), `Đoạn ${index + 1}`, take);
    });
    const again = button("Đọc lại", "redo", () =>
      void attempt(() => api.regenerate(id, index, text.value, voice.get(), speed, emotion)), "small");
    const state = h("small", { class: "muted tabular" });
    const before = playControl(() => `previous:${id}:${index}:${task(id)?.blocks[index]?.take}`, async () => {
      const take = task(id)?.blocks[index]?.take ?? 0;
      await play(`previous:${id}:${index}:${take}`, await api.blockPath(id, index, true), `Đoạn ${index + 1}, bản cũ`, take);
    }, "Nghe bản cũ");
    const useBefore = button("Dùng bản cũ", null, () => void attempt(async () => {
      const b = task(id)?.blocks[index]?.previous;
      if (!b) return;
      await api.usePrevious(id, index);
      // The boxes show what is read now, not what was tried.
      text.value = b.text;
      voice.set(b.voice);
      speedSlider.set((speed = b.speed));
      emotion = b.emotion;
      mood.value = b.emotion ?? "";
    }), "small");
    const earlier = h("div", { class: "row", hidden: true }, before, useBefore);
    const el = h("div", { class: "edit-block" },
      h("span", { class: "index" }, index + 1), text,
      h("div", { class: "edit-tools" }, block.speaker && h("strong", {}, block.speaker), voice.el,
        mood, speedSlider.el, h("div", { class: "row" }, listen, again, state), earlier));
    return {
      el,
      paint: (t: Task) => {
        const b = t.blocks[index];
        if (!b) return;
        listen.disabled = !b.done;
        again.disabled = isActive(t);
        earlier.hidden = !b.previous || isActive(t);
        useBefore.title = b.previous ? `${b.previous.voiceName}, ${duration(b.previous.seconds)}` : "";
        state.textContent = b.done ? duration(b.seconds) : isActive(t) ? "đang đọc" : "chưa đọc";
      },
    };
  });

  const paint = () => {
    const t = task(id);
    if (!t) {
      d.close();
      return;
    }
    for (const row of rows) row.paint(t);
    head.replaceChildren(
      taskRow(t, { compact: true }),
      ...(t.error ? [h("p", { class: "notice error" }, errorText(t.error))] : []),
      ...(t.lateCues ? [h("p", { class: "notice" }, `${t.lateCues} câu dài hơn khung giờ phụ đề nên các câu sau bị lùi lại một chút. Rút ngắn câu rồi đọc lại để khớp hẳn.`)] : []),
      h("div", { class: "row wrap" },
        t.status === "done" && button("Mở thư mục", "folder", () => void attempt(() => api.reveal(t.output))),
        t.status === "done" && button("Lưu bản khác", "save", () => void saveAs(t)),
        !isActive(t) && button("Xoá", "trash", () => void removeTasks([t.id]))));
  };

  const stop = subscribe((event) => {
    if ("task" in event) paint();
  });
  const d = dialog("Sửa từng đoạn", [head, h("div", { class: "edit-list" }, rows.map((r) => r.el))], { wide: true, onclose: stop });
  paint();
}

async function saveAs(t: Task) {
  const path = await save({
    title: "Lưu bản khác",
    defaultPath: `${t.title.replace(/[<>:"/\\|?*…]/g, " ").trim()}.wav`,
    filters: [{ name: "WAV", extensions: ["wav"] }, { name: "MP3", extensions: ["mp3"] }, { name: "M4A", extensions: ["m4a"] }],
  });
  if (path && (await attempt(() => api.exportTask(t.id, path)))) toast("Đã lưu tệp");
}

export const tasksChanged = new Set<() => void>();

async function removeTasks(ids: string[]): Promise<boolean> {
  const sure = await confirmDialog("Xoá tác vụ", `Xoá ${ids.length} tác vụ khỏi danh sách? Tệp âm thanh đã xuất vẫn được giữ.`, "Xoá");
  if (!sure || !(await attempt(() => api.deleteTasks(ids, false)))) return false;
  app.tasks = app.tasks.filter((t) => !ids.includes(t.id));
  tasksChanged.forEach((f) => f());
  return true;
}

type Filter = "all" | "active" | "done" | "stopped";

export function tasksPage() {
  let filter: Filter = "all";
  const picked = new Set<string>();
  const list = h("div", { class: "task-list" });
  const bar = h("div", { class: "row" });

  const matches = (t: Task) =>
    filter === "all" || (filter === "active" ? isActive(t) : filter === "done" ? t.status === "done" : t.status === "failed" || t.status === "cancelled");

  function paint() {
    const shown = app.tasks.filter(matches);
    const known = new Set(app.tasks.map((t) => t.id));
    for (const id of picked) if (!known.has(id)) picked.delete(id);
    list.replaceChildren(...(shown.length
      ? shown.map((t) => taskRow(t, {
          check: h("input", {
            type: "checkbox", class: "check", checked: picked.has(t.id), "aria-label": `Chọn ${t.title}`,
            onchange: (e: Event) => {
              if ((e.target as HTMLInputElement).checked) picked.add(t.id);
              else picked.delete(t.id);
              paintBar();
            },
          }),
        }))
      : [empty("tasks", "Chưa có tác vụ", "Các bản đọc sẽ nằm ở đây để nghe lại, sửa và xuất tệp.")]));
    paintBar();
  }

  function paintBar() {
    const stoppable = app.tasks.filter(isActive);
    bar.replaceChildren(
      ...(picked.size ? [button(`Xoá ${picked.size} mục`, "trash", () => void removeTasks([...picked]), "danger")] : []),
      ...(stoppable.length > 1
        ? [button("Dừng tất cả", "stop", () => stoppable.forEach((t) => void attempt(() => api.cancelTask(t.id))))]
        : []),
      ...(stoppable.length ? [button("Tắt máy khi xong hết", "power", () => offerPro("PRO_SHUTDOWN"), "locked")] : []),
      button("Mở thư mục xuất", "folder", () => void attempt(() => api.reveal(null))));
  }

  subscribe((event) => {
    if ("task" in event) paint();
  });
  tasksChanged.add(paint);
  paint();
  const el = h("div", { class: "page" },
    h("header", { class: "page-head" }, h("h1", {}, "Tác vụ"), bar),
    h("div", { class: "row" }, segmented<Filter>(filter,
      [["all", "Tất cả"], ["active", "Đang chạy"], ["done", "Đã xong"], ["stopped", "Lỗi và dừng"]],
      (f) => { filter = f; paint(); }).el),
    h("section", { class: "card flush" }, list));
  return { el };
}

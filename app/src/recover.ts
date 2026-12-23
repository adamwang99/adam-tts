// Data an earlier copy left somewhere else: offered back, then kept or removed.
import { open } from "@tauri-apps/plugin-dialog";
import { api, onRestoreProgress, type OldData, type Summary } from "./api";
import { attempt, button, bytes, confirmDialog, dialog, h, num, toast } from "./ui";

/** Folders the user wants to hear about again next time, not in this session. */
const LATER = "oldDataLater";

const later = (): string[] => JSON.parse(sessionStorage.getItem(LATER) ?? "[]");

const where = (d: OldData) =>
  d.place === "packaged" ? `trong thư mục riêng của ${d.owner}` : `ở ${d.path}`;

const contents = (d: OldData) =>
  [
    d.projects && `${num(d.projects)} dự án`,
    d.voices && `${num(d.voices)} giọng clone`,
    d.favorites && `${num(d.favorites)} giọng yêu thích`,
    d.models && "bộ giọng đọc đã tải",
  ].filter(Boolean).join(", ");

const added = (s: Summary) =>
  [
    `${num(s.projects)} dự án`,
    `${num(s.voices)} giọng clone`,
    `${num(s.favorites)} giọng yêu thích`,
    `${num(s.words)} từ trong từ điển`,
  ].join(", ");

/** Shows a locked dialog and resolves with the choice made in it. */
function ask<T>(title: string, body: (choose: (value: T) => void) => (Node | false)[]): Promise<T> {
  return new Promise((resolve) => {
    const d = dialog(title, body((value) => {
      d.close();
      resolve(value);
    }), { locked: true });
  });
}

/** Copies the old data in, with the progress in view. Resolves false on failure. */
async function restore(d: OldData): Promise<boolean> {
  const fill = h("i", { style: "width: 0%" });
  const status = h("p", { class: "muted" }, "Đang chuẩn bị…");
  const progress = dialog("Đang khôi phục", [
    h("p", {}, `Đang chép dữ liệu cũ về app. Đừng tắt app cho tới khi xong.`),
    h("div", { class: "bar" }, fill),
    status,
  ], { locked: true });
  const stop = await onRestoreProgress((done, total) => {
    fill.style.width = `${total ? Math.round((done / total) * 100) : 100}%`;
    status.textContent = `${bytes(done)} / ${bytes(total)}`;
  });
  let summary: Summary | null = null;
  await attempt(async () => {
    summary = await api.restoreOldData(d.path);
  });
  stop();
  progress.close();
  if (!summary) return false;
  await ask<void>("Đã khôi phục", (choose) => [
    h("p", {}, `Đã thêm ${added(summary!)}.`),
    h("div", { class: "actions" }, button("Tiếp tục", "check", () => choose(), "primary")),
  ]);
  return true;
}

async function remove(d: OldData) {
  await attempt(async () => {
    await api.removeOldData(d.path);
    toast(`Đã chuyển dữ liệu cũ vào Thùng rác, lấy lại ${bytes(d.bytes)}`);
  });
}

/** After a restore: the old copy is a spare now. */
async function offerRemoval(d: OldData) {
  const choice = await ask<"remove" | "keep">("Xoá bản cũ?", (choose) => [
    h("p", {}, `Dữ liệu đã nằm trong app. Bản cũ vẫn còn ${where(d)} và chiếm ${bytes(d.bytes)}.`),
    h("p", { class: "notice" }, "Bản cũ sẽ vào Thùng rác của Windows. Nếu Thùng rác không đủ chỗ, Windows hỏi bạn trước khi xoá hẳn."),
    h("div", { class: "actions" },
      button("Giữ lại", null, () => choose("keep")),
      button("Xoá bản cũ", "trash", () => choose("remove"), "danger")),
  ]);
  if (choice === "remove") await remove(d);
  else await attempt(() => api.keepOldData(d.path));
}

/** Not restored: the data would be lost, so warn twice before removing it. */
async function offerRemovalUnrestored(d: OldData) {
  const choice = await ask<"remove" | "keep" | "later">("Xoá dữ liệu cũ?", (choose) => [
    h("p", {}, `Bạn không khôi phục dữ liệu cũ ${where(d)}. Có thể xoá để lấy lại ${bytes(d.bytes)}.`),
    h("p", { class: "notice error" },
      `Cảnh báo: xoá là mất ${contents(d)} của bản cũ. App không lấy lại được những thứ này. Dữ liệu vào Thùng rác của Windows, nếu Thùng rác không đủ chỗ Windows sẽ hỏi trước khi xoá hẳn.`),
    h("div", { class: "actions" },
      button("Hỏi lại sau", null, () => choose("later")),
      button("Giữ lại, không hỏi nữa", null, () => choose("keep")),
      button("Xoá", "trash", () => choose("remove"), "danger")),
  ]);
  if (choice === "later") {
    sessionStorage.setItem(LATER, JSON.stringify([...later(), d.path]));
  } else if (choice === "keep") {
    await attempt(() => api.keepOldData(d.path));
  } else if (await confirmDialog("Xoá hẳn dữ liệu cũ?", `${contents(d)} của bản cũ sẽ bị xoá và không khôi phục vào app được nữa.`, "Xoá")) {
    await remove(d);
  } else {
    sessionStorage.setItem(LATER, JSON.stringify([...later(), d.path]));
  }
}

/** Offers one folder of old data. Resolves true when something came home. */
async function offer(d: OldData): Promise<boolean> {
  const choice = await ask<"restore" | "skip">("Tìm thấy dữ liệu cũ", (choose) => [
    h("p", {}, `Adam TTS tìm thấy dữ liệu của bản cũ ${where(d)}: ${contents(d)}, tổng ${bytes(d.bytes)}.`),
    d.place === "packaged" && h("p", { class: "muted" },
      `Bản cũ từng được cài từ bên trong ${d.owner}, nên Windows cất dữ liệu riêng ở đó và app không thấy.`),
    h("p", {}, "Khôi phục sẽ chép dữ liệu này về app. Những gì app đang có được giữ nguyên."),
    h("div", { class: "actions" },
      button("Bỏ qua", null, () => choose("skip")),
      button("Khôi phục", "check", () => choose("restore"), "primary")),
  ]);
  if (choice === "skip") {
    await offerRemovalUnrestored(d);
    return false;
  }
  if (!(await restore(d))) return false;
  await offerRemoval(d);
  return true;
}

/** Looks for old data when the app opens and offers each folder found. */
export async function checkOldData() {
  const found = (await api.findOldData().catch(() => [])).filter((d) => !later().includes(d.path));
  let restored = false;
  for (const d of found) restored = (await offer(d)) || restored;
  // Every page shows something of it, so start the window afresh.
  if (restored) location.reload();
}

/** The button in Settings for old data in a folder the app does not look in. */
export const oldDataButton = () =>
  button("Tìm dữ liệu cũ…", "folder", () => void attempt(async () => {
    const path = await open({ title: "Chọn thư mục có dữ liệu cũ", directory: true });
    if (!path) return;
    const d = await api.inspectOldData(path);
    if (await offer(d)) location.reload();
  }));

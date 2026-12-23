// New versions: the note at the foot of the menu and the card in the settings.
import { listen } from "@tauri-apps/api/event";
import { api, errorText, type NewVersion } from "./api";
import { app, saveSettings } from "./state";
import { attempt, button, h, toggle } from "./ui";

const FIRST_LOOK = 10_000;
const EVERY = 6 * 60 * 60 * 1000;
const RELEASES = "https://github.com/adamwang99/adam-tts/releases/latest";

let found: NewVersion | null = null;
let percent: number | null = null;
let status = "";
let hidden = false;
/** The version already fetched; it is installed when the app closes. */
let ready = "";
const painters = new Set<() => void>();
const paint = () => painters.forEach((f) => f());

async function look(asked: boolean) {
  if (percent !== null) return;
  if (asked) status = "Đang kiểm tra…";
  paint();
  try {
    found = await api.checkUpdate();
    if (asked) hidden = false;
    status = found ? "" : "Bạn đang dùng bản mới nhất.";
    if (found?.installable && app.settings.checkUpdates && ready !== found.version) void fetchQuietly(found.version);
  } catch (error) {
    // Being offline is normal for this app; only say so to somebody who asked.
    if (asked) status = errorText(error);
  }
  paint();
}

/** Without the network this fails; the next look tries again. */
async function fetchQuietly(version: string) {
  try {
    await api.downloadUpdate();
    ready = version;
    paint();
  } catch { /* the note still offers the update by hand */ }
}

async function install() {
  if (!found || percent !== null) return;
  if (!found.installable) {
    await attempt(() => api.openSite(RELEASES));
    return;
  }
  percent = 0;
  paint();
  // The app closes by itself when this works.
  await attempt(api.installUpdate);
  percent = null;
  paint();
}

const installButton = () => {
  const label = percent !== null ? (percent < 100 ? `Đang tải ${percent}%` : "Đang cài…") : found?.installable ? "Nâng cấp ngay" : "Tải về";
  const el = button(label, percent === null ? "save" : null, () => void install(), "primary small");
  el.disabled = percent !== null;
  return el;
};

/** For the foot of the menu; takes no room until there is something new. */
export function updateNote() {
  const el = h("div", { class: "update-note", role: "status" });
  painters.add(() => {
    el.hidden = !found || hidden;
    if (!found) return;
    const later = button("Để sau", null, () => { hidden = true; paint(); }, "small quiet");
    el.replaceChildren(
      h("strong", {}, `Đã có bản ${found.version}`),
      h("small", {}, ready === found.version && app.settings.checkUpdates ? "Đã tải xong. App tự nâng cấp khi bạn đóng app. Giọng và dự án giữ nguyên."
        : found.installable ? "App sẽ đóng rồi tự mở lại. Giọng và dự án giữ nguyên." : "Bản chạy không cần cài phải tải về và thay bằng tay."),
      h("div", { class: "row" }, installButton(), percent === null && later));
  });
  el.hidden = true;
  return el;
}

export function updateCard() {
  const el = h("div", { class: "row between wrap" });
  const fill = () => {
    const look_ = button("Kiểm tra ngay", "redo", () => void look(true));
    look_.disabled = percent !== null || status === "Đang kiểm tra…";
    el.replaceChildren(
      h("div", { class: "field" },
        h("span", {}, found ? `Đã có bản ${found.version}, bạn đang dùng ${app.version}.` : status || `Bạn đang dùng bản ${app.version}.`),
        toggle("Tự nâng cấp khi có bản mới", app.settings.checkUpdates, (on) => {
          saveSettings({ checkUpdates: on });
          if (on) void look(false);
          paint();
        })),
      found ? installButton() : look_);
  };
  painters.add(() => el.isConnected && fill());
  fill();
  return h("section", { class: "card" }, h("h2", {}, "Cập nhật"), el);
}

/** The public feed has the free edition only; Pro gets its versions with the licence. */
export function watchForUpdates() {
  if (app.pro) return;
  void listen<number>("update", (event) => {
    if (percent === null) return;
    percent = event.payload;
    paint();
  });
  const maybe = () => void (app.settings.checkUpdates && look(false));
  setTimeout(maybe, FIRST_LOOK);
  setInterval(maybe, EVERY);
}

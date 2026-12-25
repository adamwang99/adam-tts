import "@fontsource/be-vietnam-pro/400.css";
import "@fontsource/be-vietnam-pro/500.css";
import "@fontsource/be-vietnam-pro/600.css";
import "@fontsource/be-vietnam-pro/700.css";
import "@fontsource/playfair-display/700.css";
import "./styles.css";
import logo from "./logo.png";
import { aboutPage } from "./about";
import { errorText } from "./api";
import { clonePage, voicesPage } from "./clone";
import { srtPage, textPage } from "./compose";
import { homePage, installCard } from "./home";
import { playerBar } from "./player";
import { PRO_PAGES } from "./pro";
import { checkOldData } from "./recover";
import { dictionaryPage, savedTheme, setTheme, settingsPage } from "./settings";
import { app, download, isActive, onDownload, refresh, saveSettings, setDownload, start, subscribe } from "./state";
import { freeLabel, systemMeters } from "./system";
import { tasksPage } from "./tasks";
import { attempt, button, dialog, h, icon, toast, type Dialog, type IconName } from "./ui";
import { updateNote, watchForUpdates } from "./update";
import { offerPro, reasonIn } from "./upgrade";
import { listenForAuditions } from "./voices";

interface Page {
  el: HTMLElement;
  show?: () => void;
  hide?: () => void;
}

const MENU = [
  ["home", "Tổng quan", "home"],
  ["text", "Tạo giọng nói", "speak"],
  ["script", "Kịch bản nhiều giọng", "script"],
  ["batch", "Chạy hàng loạt", "batch"],
  ["srt", "Lồng tiếng SRT", "srt"],
  ["voices", "Thư viện giọng", "voices"],
  ["clone", "Clone giọng", "clone"],
  ["tasks", "Tác vụ", "tasks"],
  ["dictionary", "Từ điển phát âm", "book"],
  ["settings", "Cài đặt", "settings"],
  ["about", "Giới thiệu", "info"],
] as const satisfies readonly (readonly [string, string, IconName])[];

type PageName = (typeof MENU)[number][0];

/** The pages that read or clone, so they need an engine. */
const ENGINE_PAGES: readonly PageName[] = ["text", "script", "batch", "srt", "voices", "clone"];

const isLocked = (name: PageName) => !app.pro && (name === "script" || name === "batch");

const TERMS = [
  "Chỉ clone giọng của bạn, hoặc giọng mà chủ giọng đã đồng ý.",
  "Không dùng để giả mạo người khác, lừa đảo hay đưa tin sai sự thật.",
  "Ghi rõ đây là giọng AI khi đăng nội dung có thể khiến người nghe hiểu lầm.",
  "Bạn chịu trách nhiệm về nội dung mình tạo ra.",
];

function welcome() {
  if (app.settings.acceptedTerms) return;
  const d: Dialog = dialog("Trước khi bắt đầu", [
    h("p", {}, "Adam TTS đọc văn bản và clone giọng ngay trên máy. Khi dùng app, bạn đồng ý:"),
    h("ul", {}, TERMS.map((t) => h("li", {}, t))),
    h("div", { class: "actions" }, button("Tôi đồng ý", "check", () => {
      saveSettings({ acceptedTerms: true });
      d.close();
    }, "primary")),
  ], { locked: true });
}

function build() {
  const pages = new Map<PageName, Page>();
  const main = h("main", {});
  const count = h("span", { class: "count", hidden: true });
  let current: PageName | null = null;

  const links = new Map(MENU.map(([name, label, glyph]) => [name, h("button", {
    type: "button", class: isLocked(name) && "locked", title: isLocked(name) && "Có trong bản Pro", onclick: () => go(name),
  },
    icon(glyph, 20), h("span", {}, label), name === "tasks" && count)]));

  const useVoice = (id: string) => {
    go("text");
    (pages.get("text") as ReturnType<typeof textPage>).useVoice(id);
  };

  // Pages needing an engine are rebuilt once one is installed.
  const rebuild = () => {
    for (const name of ENGINE_PAGES) {
      pages.get(name)?.el.remove();
      pages.delete(name);
    }
  };

  const make: Record<PageName, () => Page> = {
    home: () => homePage(go),
    text: () => needsEngine("Tạo giọng nói", textPage),
    script: () => needsEngine("Kịch bản nhiều giọng", PRO_PAGES.script!),
    batch: () => needsEngine("Chạy hàng loạt", PRO_PAGES.batch!),
    srt: () => needsEngine("Lồng tiếng từ SRT", srtPage),
    voices: () => needsEngine("Thư viện giọng", () => voicesPage(useVoice, () => go("clone"))),
    clone: () => clonePage(useVoice),
    tasks: tasksPage,
    dictionary: dictionaryPage,
    settings: () => settingsPage(rebuild),
    about: aboutPage,
  };

  function needsEngine(title: string, page: () => Page): Page {
    if (app.vietnamese.installed || app.english.installed) return page();
    return { el: h("div", { class: "page narrow" }, h("header", { class: "page-head" }, h("h1", {}, title)), installCard()) };
  }

  function open(name: PageName) {
    let page = pages.get(name);
    if (!page) {
      page = make[name]();
      pages.set(name, page);
      main.appendChild(page.el);
    }
    for (const [other, { el }] of pages) el.hidden = other !== name;
    page.show?.();
    main.scrollTop = 0;
    dim();
  }

  /** While an engine downloads, only its card and the pages without voices stay in use. */
  function dim() {
    for (const name of ENGINE_PAGES) links.get(name)!.inert = !!download;
    for (const { el } of pages.values()) {
      const card = el.querySelector(":scope > .install");
      for (const part of el.children) (part as HTMLElement).inert = !!download && !!card && part !== card;
    }
  }
  onDownload(dim);
  subscribe((event) => {
    if (event.type !== "installed") return;
    void attempt(async () => {
      await refresh();
      rebuild();
      pages.get("settings")?.el.remove();
      pages.delete("settings");
      setDownload(null);
      if (current) open(current);
      toast("Đã cài xong bộ giọng đọc, dùng được rồi");
    });
  });

  function go(name: PageName) {
    if (isLocked(name)) return offerPro(name === "script" ? "PRO_SCRIPT" : "PRO_BATCH");
    if (download && ENGINE_PAGES.includes(name) && name !== current) return toast("Đang tải bộ giọng đọc. Tải xong trang này sẽ mở lại", "error");
    if (current && current !== name) pages.get(current)?.hide?.();
    current = name;
    for (const [other, link] of links) link.toggleAttribute("aria-current", other === name);
    open(name);
  }

  const paintCount = () => {
    const active = app.tasks.filter(isActive).length;
    count.hidden = !active;
    count.textContent = String(active);
  };
  subscribe(paintCount);
  // A file can turn out too long only while it is being read.
  subscribe((event) => {
    const reason = event.type === "task" && event.task.status === "failed" && reasonIn(event.task.error ?? "");
    if (reason) offerPro(reason);
  });
  paintCount();

  document.body.append(
    h("nav", { "aria-label": "Trang" },
      h("div", { class: "brand" }, h("img", { src: logo, alt: "" }), h("div", {}, h("strong", {}, "Adam TTS ", h("span", { class: "version" }, app.version)), h("small", {}, "by Adam Uses AI"))),
      // What this edition leaves to Pro goes below what it does.
      [...links].sort(([a], [b]) => +isLocked(a) - +isLocked(b)).map(([, link]) => link),
      systemMeters(), h("div", { class: "nav-foot" }, updateNote(), !app.pro && freeLabel())),
    main, playerBar);
  go("home");
}

setTheme(savedTheme());
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => setTheme(savedTheme()));
start().then(() => {
  listenForAuditions();
  build();
  welcome();
  void checkOldData();
  watchForUpdates();
}, (error) => document.body.append(h("p", { class: "notice error" }, errorText(error))));

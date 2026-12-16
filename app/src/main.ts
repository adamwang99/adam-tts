import "@fontsource/be-vietnam-pro/400.css";
import "@fontsource/be-vietnam-pro/500.css";
import "@fontsource/be-vietnam-pro/600.css";
import "@fontsource/be-vietnam-pro/700.css";
import "@fontsource/playfair-display/700.css";
import "./styles.css";
import logo from "./logo.png";
import { errorText } from "./api";
import { clonePage, voicesPage } from "./clone";
import { srtPage, textPage } from "./compose";
import { homePage, installCard } from "./home";
import { playerBar } from "./player";
import { scriptPage } from "./script";
import { dictionaryPage, savedTheme, setTheme, settingsPage } from "./settings";
import { app, isActive, refresh, saveSettings, start, subscribe } from "./state";
import { tasksPage } from "./tasks";
import { attempt, button, dialog, h, icon, type Dialog, type IconName } from "./ui";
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
  ["srt", "Lồng tiếng SRT", "srt"],
  ["voices", "Thư viện giọng", "voices"],
  ["clone", "Clone giọng", "clone"],
  ["tasks", "Tác vụ", "tasks"],
  ["dictionary", "Từ điển phát âm", "book"],
  ["settings", "Cài đặt", "settings"],
] as const satisfies readonly (readonly [string, string, IconName])[];

type PageName = (typeof MENU)[number][0];

const TERMS = [
  "Chỉ clone giọng của bạn, hoặc giọng mà chủ giọng đã đồng ý.",
  "Không dùng để giả mạo người khác, lừa đảo hay đưa tin sai sự thật.",
  "Ghi rõ đây là giọng AI khi đăng nội dung có thể khiến người nghe hiểu lầm.",
  "Bạn chịu trách nhiệm về nội dung mình tạo ra.",
];

function welcome() {
  if (app.settings.acceptedTerms) return;
  const d: Dialog = dialog("Trước khi bắt đầu", [
    h("p", {}, "Chicken TTS đọc văn bản và clone giọng ngay trên máy. Khi dùng app, bạn đồng ý:"),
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

  const links = new Map(MENU.map(([name, label, glyph]) => [name, h("button", { type: "button", onclick: () => go(name) },
    icon(glyph, 20), h("span", {}, label), name === "tasks" && count)]));

  const useVoice = (id: string) => {
    go("text");
    (pages.get("text") as ReturnType<typeof textPage>).useVoice(id);
  };

  // Pages needing an engine are rebuilt once one is installed.
  const rebuild = () => {
    for (const name of ["text", "script", "srt", "voices", "clone"] as const) {
      pages.get(name)?.el.remove();
      pages.delete(name);
    }
  };

  const make: Record<PageName, () => Page> = {
    home: () => homePage(go),
    text: () => needsEngine("Tạo giọng nói", textPage),
    script: () => needsEngine("Kịch bản nhiều giọng", scriptPage),
    srt: () => needsEngine("Lồng tiếng từ SRT", srtPage),
    voices: () => needsEngine("Thư viện giọng", () => voicesPage(useVoice, () => go("clone"))),
    clone: () => clonePage(useVoice),
    tasks: tasksPage,
    dictionary: dictionaryPage,
    settings: () => settingsPage(rebuild),
  };

  function needsEngine(title: string, page: () => Page): Page {
    if (app.vietnamese.installed || app.english.installed) return page();
    const ready = () => void attempt(async () => {
      await refresh();
      rebuild();
      if (current) open(current);
    });
    return { el: h("div", { class: "page narrow" }, h("header", { class: "page-head" }, h("h1", {}, title)), installCard(ready)) };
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
  }

  function go(name: PageName) {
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
  paintCount();

  document.body.append(
    h("nav", { "aria-label": "Trang" },
      h("div", { class: "brand" }, h("img", { src: logo, alt: "" }), h("div", {}, h("strong", {}, "Chicken TTS"), h("small", {}, `Phiên bản ${app.version}`))),
      [...links.values()]),
    main, playerBar);
  go("home");
}

setTheme(savedTheme());
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => setTheme(savedTheme()));
start().then(() => {
  listenForAuditions();
  build();
  welcome();
}, (error) => document.body.append(h("p", { class: "notice error" }, errorText(error))));

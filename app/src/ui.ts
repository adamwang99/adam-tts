// Small DOM toolkit: element builder, icons, toasts, dialogs, form controls.
import { errorText } from "./api";
import { offerPro, reasonIn } from "./upgrade";

type Child = Node | string | number | null | undefined | false | Child[];
type Props = Record<string, unknown>;

/** Build an element. `onclick`-style keys are listeners, `class` is the class list. */
export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Props = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key === "class") el.className = String(value);
    else if (key === "style") el.style.cssText = String(value);
    else if (key.startsWith("on")) el.addEventListener(key.slice(2), value as EventListener);
    else if (key in el && !key.includes("-")) Reflect.set(el, key, value);
    else el.setAttribute(key, value === true ? "" : String(value));
  }
  append(el, children);
  return el;
}

function append(el: Node, children: Child[]) {
  for (const child of children) {
    if (Array.isArray(child)) append(el, child);
    else if (child || child === 0) el.appendChild(child instanceof Node ? child : document.createTextNode(String(child)));
  }
}

const ICONS = {
  home: "M3 11.5 12 4l9 7.5M5.5 9.5V20h13V9.5M10 20v-5.5h4V20",
  speak: "M4 10v4M8 6.5v11M12 3.5v17M16 7.5v9M20 10v4",
  script: "M4 5h11v8H8l-4 3.5zM18 9h2v10.5L16.5 17H10",
  batch: "M4 5h16v4H4zM4 11h16v4H4zM4 17h16v3H4zM7.500 7h.010M7.500 13h.010",
  srt: "M3 5.5h18v13H3zM6.5 11h3M12 11h5.5M6.5 14.5H12M14.5 14.5h3",
  voices: "M9 11.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7ZM2.5 20c.4-3.6 3-5.5 6.5-5.5s6.100 1.900 6.500 5.500M16.500 5.500a6 6 0 0 1 0 6M19.300 3.500a9.500 9.500 0 0 1 0 10",
  clone: "M12 14.5a3.500 3.500 0 0 0 3.500-3.500V6.500a3.500 3.500 0 0 0-7 0V11a3.500 3.500 0 0 0 3.500 3.500ZM5.500 11a6.500 6.500 0 0 0 13 0M12 17.500V21M8.500 21h7",
  tasks: "M9 6h11M9 12h11M9 18h11M4 6l1 1 1.800-2M4 12l1 1 1.800-2M4 18l1 1 1.800-2",
  book: "M5 4.500h11a2.500 2.500 0 0 1 2.500 2.500v13H7.500A2.500 2.500 0 0 1 5 17.500zM5 17.500A2.500 2.500 0 0 1 7.500 15h11M9 8.500h5.500",
  settings: "M4 7h9M17 7h3M4 17h3M11 17h9M15 9.500a2.500 2.500 0 1 0 0-5 2.500 2.500 0 0 0 0 5ZM9 19.500a2.500 2.500 0 1 0 0-5 2.500 2.500 0 0 0 0 5Z",
  play: "M7 4.500v15l12-7.500z",
  pause: "M8 5v14M16 5v14",
  star: "m12 3.500 2.600 5.400 5.900.800-4.300 4.100 1 5.900L12 16.900l-5.200 2.800 1-5.900L3.500 9.700l5.900-.800z",
  trash: "M4.500 7h15M9.500 7V4.500h5V7M6.500 7l.800 13h9.400l.800-13M10.200 11v5.500M13.800 11v5.500",
  folder: "M3.500 6h6l2 2.500h9V19h-17z",
  file: "M6 3.500h8l4.500 4.500v12.500H6zM14 3.500V8h4.500",
  plus: "M12 5v14M5 12h14",
  close: "m6 6 12 12M18 6 6 18",
  redo: "M19.500 12a7.500 7.500 0 1 1-2.300-5.400M19.500 3.500v4h-4",
  stop: "M6.500 6.500h11v11h-11z",
  power: "M12 3v8M7.2 6.2a7.500 7.500 0 1 0 9.600 0",
  save: "M12 4v11M7.500 10.500 12 15l4.500-4.500M4.500 19.500h15",
  edit: "m5 19 .800-3.800L16 5l3 3L8.800 18.200zM14 7l3 3",
  up: "m6 14.500 6-6 6 6",
  down: "m6 9.500 6 6 6-6",
  previous: "m14.500 6-6 6 6 6",
  next: "m9.500 6 6 6-6 6",
  info: "M12 20.500a8.500 8.500 0 1 0 0-17 8.500 8.500 0 0 0 0 17ZM12 11v5.500M12 7.500v.500",
  check: "m5 12.500 4.500 4.500L19 7.500",
  clock: "M12 20.500a8.500 8.500 0 1 0 0-17 8.500 8.500 0 0 0 0 17ZM12 7.500V12l3 2",
  medal: "M12 20.500a5.500 5.500 0 1 0 0-11 5.500 5.500 0 0 0 0 11ZM8.500 10.500 5.500 3.500h4L12 9M15.500 10.500l3-7h-4L12 9",
  search: "M11 17.500a6.500 6.500 0 1 0 0-13 6.500 6.500 0 0 0 0 13ZM15.800 15.800 20 20",
  moon: "M19.500 14.500A8 8 0 0 1 9.500 4.500a8 8 0 1 0 10 10Z",
  sun: "M12 16.500a4.500 4.500 0 1 0 0-9 4.500 4.500 0 0 0 0 9ZM12 2.500v2M12 19.500v2M2.500 12h2M19.500 12h2M5.300 5.300l1.400 1.400M17.300 17.300l1.400 1.400M18.700 5.300l-1.400 1.400M6.700 17.300l-1.400 1.400",
} as const;

export type IconName = keyof typeof ICONS;

export function icon(name: IconName, size = 18): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  svg.setAttribute("aria-hidden", "true");
  svg.classList.add("icon", `icon-${name}`);
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", ICONS[name]);
  svg.appendChild(path);
  return svg;
}

export function button(label: string, name: IconName | null, onclick: (e: MouseEvent) => void, kind = "") {
  return h("button", { class: `btn ${kind}`, type: "button", onclick }, name && icon(name), h("span", {}, label));
}

export function iconButton(title: string, name: IconName, onclick: (e: MouseEvent) => void, kind = "") {
  const props = { class: `icon-btn ${kind}`, type: "button", title, "aria-label": title, onclick };
  return h("button", props, icon(name));
}

// ---- messages ----

const toasts = h("div", { class: "toasts", role: "status", "aria-live": "polite" });

export function toast(message: string, kind: "ok" | "error" = "ok") {
  if (!toasts.isConnected) document.body.appendChild(toasts);
  const el = h("div", { class: `toast ${kind}` }, icon(kind === "ok" ? "check" : "info"), h("span", {}, message));
  toasts.appendChild(el);
  setTimeout(() => el.remove(), kind === "ok" ? 3500 : 8000);
}

/** Run an async action and show its failure. Resolves to whether it succeeded. */
export async function attempt(action: () => Promise<unknown>): Promise<boolean> {
  try {
    await action();
    return true;
  } catch (error) {
    const reason = reasonIn(String(error));
    if (reason) offerPro(reason);
    else toast(errorText(error), "error");
    return false;
  }
}

// ---- dialogs and popovers ----

export interface Dialog {
  el: HTMLElement;
  close: () => void;
}

/** Closes on Esc, the X button, or a press that starts and ends outside. */
export function dialog(title: string, body: Child, options: { wide?: boolean; locked?: boolean; onclose?: () => void } = {}): Dialog {
  const before = document.activeElement as HTMLElement | null;
  const close = () => {
    if (!veil.isConnected) return;
    veil.remove();
    document.removeEventListener("keydown", onkey);
    options.onclose?.();
    before?.focus?.();
  };
  const onkey = (e: KeyboardEvent) => {
    const top = [...document.querySelectorAll(".veil")].pop();
    if (e.key === "Escape" && !options.locked && top === veil) close();
  };
  let pressedOutside = false;
  const panel = h(
    "section",
    { class: `dialog ${options.wide ? "wide" : ""}`, role: "dialog", "aria-modal": "true", "aria-label": title, tabIndex: -1 },
    h("header", {}, h("h2", {}, title), !options.locked && iconButton("Đóng", "close", close)),
    h("div", { class: "dialog-body" }, body),
  );
  const veil = h("div", {
    class: "veil",
    onmousedown: (e: MouseEvent) => (pressedOutside = e.target === veil),
    onclick: (e: MouseEvent) => e.target === veil && pressedOutside && !options.locked && close(),
  }, panel);
  document.body.appendChild(veil);
  document.addEventListener("keydown", onkey);
  panel.focus();
  return { el: panel, close };
}

export function confirmDialog(title: string, message: string, action: string): Promise<boolean> {
  return new Promise((resolve) => {
    let answer = false;
    const finish = (value: boolean) => {
      answer = value;
      d.close();
    };
    const d = dialog(
      title,
      [
        h("p", {}, message),
        h("div", { class: "actions" }, button("Thôi", null, () => finish(false)), button(action, null, () => finish(true), "danger")),
      ],
      { onclose: () => resolve(answer) },
    );
  });
}

/** The small (i) button that keeps details out of sight until asked for. */
export function details(title: string, content: () => Child) {
  const trigger = iconButton(title, "info", () => {
    const open = document.querySelector(".popover");
    open?.remove();
    if (open?.getAttribute("data-title") === title) return;
    const pop = h("div", { class: "popover", "data-title": title }, h("strong", {}, title), content());
    document.body.appendChild(pop);
    const at = trigger.getBoundingClientRect();
    pop.style.left = `${Math.max(12, Math.min(at.left, innerWidth - pop.offsetWidth - 16))}px`;
    const below = at.bottom + 8;
    pop.style.top = `${below + pop.offsetHeight > innerHeight ? Math.max(12, at.top - pop.offsetHeight - 8) : below}px`;
    const dismiss = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key !== "Escape" : pop.contains(e.target as Node) || trigger.contains(e.target as Node)) return;
      pop.remove();
      document.removeEventListener("mousedown", dismiss);
      document.removeEventListener("keydown", dismiss);
    };
    document.addEventListener("mousedown", dismiss);
    document.addEventListener("keydown", dismiss);
  }, "small");
  return trigger;
}

// ---- form controls ----

export function field(label: string, control: HTMLElement, hint?: string) {
  return h("label", { class: "field" }, h("span", { class: "label" }, label), control, hint && h("small", {}, hint));
}

export function select<T extends string>(value: T, options: [T, string][], onchange: (value: T) => void) {
  const el = h("select", { onchange: () => onchange(el.value as T) }, options.map(([v, text]) => h("option", { value: v }, text)));
  el.value = value;
  return el;
}

export function slider(
  label: string,
  range: { min: number; max: number; step: number; value: number; show: (v: number) => string },
  onchange: (value: number) => void,
) {
  const out = h("output", {}, range.show(range.value));
  const paint = () => {
    out.textContent = range.show(input.valueAsNumber);
    input.style.setProperty("--fill", `${((input.valueAsNumber - range.min) / (range.max - range.min)) * 100}%`);
  };
  const input = h("input", {
    type: "range", min: range.min, max: range.max, step: range.step,
    oninput: () => {
      paint();
      onchange(input.valueAsNumber);
    },
  });
  input.value = String(range.value);
  paint();
  return {
    el: h("label", { class: "field" }, h("span", { class: "label" }, label, out), input),
    set: (value: number) => {
      input.value = String(value);
      paint();
    },
  };
}

export function toggle(label: string, checked: boolean, onchange: (on: boolean) => void) {
  const input = h("input", { type: "checkbox", checked, onchange: () => onchange(input.checked) });
  return h("label", { class: "toggle" }, input, h("span", { class: "switch" }), h("span", {}, label));
}

/** One choice of a few, shown side by side. */
export function segmented<T extends string>(value: T, options: [T, string][], onchange: (value: T) => void) {
  const buttons = options.map(([key, text]) =>
    h("button", { type: "button", "data-key": key, onclick: () => { set(key); onchange(key); } }, text));
  const set = (key: T | null) => {
    for (const b of buttons) b.setAttribute("aria-pressed", String(b.dataset.key === key));
  };
  set(value);
  return { el: h("div", { class: "segmented", role: "group" }, buttons), set };
}

export const empty = (name: IconName, title: string, text: string, action?: HTMLElement) =>
  h("div", { class: "empty" }, icon(name, 34), h("strong", {}, title), h("p", {}, text), action);

// ---- numbers ----

const NUMBER = new Intl.NumberFormat("vi-VN");
const DECIMAL = new Intl.NumberFormat("vi-VN", { maximumFractionDigits: 1 });

export const num = (value: number) => NUMBER.format(Math.round(value));
export const dec = (value: number) => DECIMAL.format(value);
const FIXED = new Intl.NumberFormat("vi-VN", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
/** Two decimals, so a slider's label keeps its width. */
export const times = (value: number) => `${FIXED.format(value)}×`;
export const secondsText = (ms: number) => `${FIXED.format(ms / 1000)} giây`;

export function duration(seconds: number): string {
  const s = Math.round(seconds);
  const pad = (n: number) => String(n).padStart(2, "0");
  return s >= 3600 ? `${Math.floor(s / 3600)}:${pad(Math.floor((s % 3600) / 60))}:${pad(s % 60)}` : `${Math.floor(s / 60)}:${pad(s % 60)}`;
}

export function bytes(value: number): string {
  return value >= 1e9 ? `${dec(value / 1e9)} GB` : `${num(value / 1e6)} MB`;
}

export function when(ms: number): string {
  const date = new Date(ms);
  const time = date.toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" });
  return date.toDateString() === new Date().toDateString() ? `Hôm nay ${time}` : `${date.toLocaleDateString("vi-VN")} ${time}`;
}

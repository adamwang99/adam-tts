// The foot of the menu: how busy the computer is, and that the app is free.
import { api, type Machine } from "./api";
import { app } from "./state";
import { bytes, h, icon, num } from "./ui";

const EVERY = 3000;
const OPEN = "systemOpen";

const meter = (label: string, percent: number) =>
  h("span", { class: "meter" },
    h("span", { class: "row between tabular" }, h("span", {}, label), `${num(percent)}%`),
    h("span", { class: "bar" }, h("i", { style: `width:${Math.min(100, percent)}%` })));

const line = (label: string, value: string) =>
  h("div", { class: "row between tabular" }, h("span", {}, label), h("span", {}, value));

/** Two small bars; a click opens the details. */
export function systemMeters() {
  const bars = h("button", { type: "button", class: "meters", title: "Thông tin hệ thống" });
  const more = h("div", { class: "system-more" });
  const show = (open: boolean) => {
    more.hidden = !open;
    bars.setAttribute("aria-expanded", String(open));
    localStorage.setItem(OPEN, open ? "1" : "");
  };
  bars.addEventListener("click", () => show(!!more.hidden));
  show(localStorage.getItem(OPEN) === "1");

  const paint = (m: Machine) => {
    bars.replaceChildren(meter("CPU", m.cpuPercent), meter("RAM", (m.memoryUsed / m.memoryTotal) * 100));
    more.replaceChildren(
      line("Luồng CPU", num(app.cores)),
      line("RAM", `${bytes(m.memoryUsed)} / ${bytes(m.memoryTotal)}`),
      line("App đang dùng", bytes(m.appMemory)),
      line("Ổ đĩa trống", bytes(m.diskFree)));
  };
  const measure = async () => {
    if (!document.hidden) paint(await api.machine());
  };
  // Only figures to look at: without them the app works all the same.
  const timer = window.setInterval(() => void measure().catch(() => clearInterval(timer)), EVERY);
  void measure().catch(() => {});
  return h("div", { class: "system" }, bars, more);
}

export const freeLabel = () =>
  h("div", { class: "free-label", title: "Miễn phí cho mục đích phi thương mại" }, icon("check", 16), "Miễn phí vĩnh viễn");

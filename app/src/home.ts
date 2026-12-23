// The overview: what was made, how it is going, and the next milestone.
import { api, type Day } from "./api";
import { app, download, setDownload, subscribe } from "./state";
import { taskRow, tasksChanged } from "./tasks";
import { attempt, bytes, button, dec, details, dialog, duration, empty, h, icon, num, type IconName } from "./ui";

const CHART_DAYS = 14;

const MILESTONES: [number, string, string][] = [
  [1, "Lời đầu tiên", "Phút âm thanh đầu tiên đã ra đời."],
  [10, "Khởi động giọng", "Đủ cho vài video ngắn."],
  [60, "Một giờ phát sóng", "Bằng một tập podcast trọn vẹn."],
  [300, "Người kể chuyện", "Năm giờ đọc không biết mệt."],
  [600, "Phòng thu tại gia", "Mười giờ âm thanh, ngay trên máy của bạn."],
  [1800, "Sách nói", "Ba mươi giờ, đủ cho vài cuốn sách."],
  [6000, "Đài phát thanh", "Một trăm giờ giọng nói."],
];

const localDate = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

function lastDays(): { date: Date; day: Day | undefined }[] {
  return Array.from({ length: CHART_DAYS }, (_, i) => {
    const date = new Date();
    date.setDate(date.getDate() - (CHART_DAYS - 1 - i));
    return { date, day: app.days[localDate(date)] };
  });
}

function totals(): Day {
  const sum: Day = { seconds: 0, chars: 0, files: 0, renderSeconds: 0 };
  for (const d of Object.values(app.days)) {
    sum.seconds += d.seconds;
    sum.chars += d.chars;
    sum.files += d.files;
    sum.renderSeconds += d.renderSeconds;
  }
  return sum;
}

function kpi(name: IconName, label: string, value: string, note: string, more?: HTMLElement) {
  return h("article", { class: "card kpi" },
    h("div", { class: "row between" }, h("span", { class: "label" }, label, more), h("span", { class: "kpi-icon" }, icon(name))),
    h("strong", { class: "figure" }, value),
    h("small", {}, note));
}

/** A round number at or above the largest value, so the axis reads easily. */
function niceTop(max: number): number {
  if (max <= 0) return 1;
  const unit = 10 ** Math.floor(Math.log10(max));
  return [1, 2, 5, 10].map((m) => m * unit).find((v) => v >= max) ?? max;
}

function chart() {
  const days = lastDays();
  const minutes = days.map(({ day }) => (day?.seconds ?? 0) / 60);
  const top = niceTop(Math.max(...minutes));
  const tip = h("div", { class: "tip", hidden: true });
  const bars = days.map(({ date, day }, i) => {
    const label = date.toLocaleDateString("vi-VN", { day: "2-digit", month: "2-digit" });
    const show = (e: Event) => {
      const column = e.currentTarget as HTMLElement;
      tip.replaceChildren(h("strong", {}, `${dec(minutes[i])} phút`), h("small", {}, `${label} · ${day?.files ?? 0} tệp · ${num(day?.chars ?? 0)} ký tự`));
      tip.hidden = false;
      const half = tip.offsetWidth / 2;
      const width = column.parentElement?.clientWidth ?? 0;
      tip.style.left = `${Math.max(half, Math.min(width - half, column.offsetLeft + column.offsetWidth / 2))}px`;
    };
    const hide = () => (tip.hidden = true);
    return h("div", {
      class: "column", tabIndex: 0, role: "img", "aria-label": `${label}: ${dec(minutes[i])} phút`,
      onmouseenter: show, onfocus: show, onmouseleave: hide, onblur: hide,
    }, h("div", { class: "track" }, h("i", { style: `height:${(minutes[i] / top) * 100}%` })),
    h("small", { class: "tabular" }, i % 2 === 1 ? label : " "));
  });
  const table = () => h("table", {}, h("tr", {}, ["Ngày", "Phút", "Tệp", "Ký tự"].map((t) => h("th", {}, t))),
    days.map(({ date, day }, i) => h("tr", {}, [date.toLocaleDateString("vi-VN"), dec(minutes[i]), num(day?.files ?? 0), num(day?.chars ?? 0)].map((t) => h("td", {}, t)))));
  return h("section", { class: "card" },
    h("div", { class: "row between" }, h("h2", {}, "Phút âm thanh 14 ngày"), details("Số liệu từng ngày", table)),
    minutes.some((m) => m > 0)
      ? h("div", { class: "chart" },
          h("div", { class: "axis tabular" }, h("span", {}, dec(top)), h("span", {}, dec(top / 2)), h("span", {}, "0")),
          h("div", { class: "plot" }, bars, tip))
      : empty("speak", "Chưa có số liệu", "Biểu đồ hiện ra sau bản đọc đầu tiên."));
}

function milestones(minutes: number) {
  const reached = MILESTONES.filter(([goal]) => minutes >= goal);
  const next = MILESTONES.find(([goal]) => minutes < goal);
  const last = reached.at(-1);
  const percent = next ? (minutes / next[0]) * 100 : 100;
  const showAll = () => dialog("Thành tích", h("div", { class: "medals" }, MILESTONES.map(([goal, name, text]) =>
    h("div", { class: minutes >= goal ? "medal on" : "medal" }, icon("medal", 28), h("strong", {}, name), h("small", {}, text), h("small", { class: "tabular" }, `${num(goal)} phút`)))));
  return h("section", { class: "banner" },
    h("span", { class: "banner-medal" }, icon("medal", 34)),
    h("div", { class: "banner-text" },
      h("h2", {}, last ? last[1] : "Sẵn sàng cất tiếng"),
      h("p", {}, last ? last[2] : "Tạo bản đọc đầu tiên để mở thành tích."),
      h("div", { class: "bar" }, h("i", { style: `width:${percent}%` })),
      h("small", {}, next ? `Còn ${dec(next[0] - minutes)} phút nữa tới “${next[1]}”` : "Đã mở mọi thành tích")),
    h("button", { class: "medal-button", type: "button", onclick: showAll }, icon("medal", 16), `${reached.length}/${MILESTONES.length}`));
}

export function homePage(go: (page: "text" | "tasks" | "clone") => void) {
  const el = h("div", { class: "page" });

  function paint() {
    const sum = totals();
    const today = app.days[localDate(new Date())];
    const clones = app.voices.filter((v) => v.kind === "clone").length;
    const recent = app.tasks.slice(0, 5);
    el.replaceChildren(
      h("header", { class: "page-head" }, h("h1", {}, "Tổng quan"), button("Tạo giọng nói", "speak", () => go("text"), "primary")),
      h("div", { class: "kpis" },
        kpi("speak", "Âm thanh đã tạo", sum.seconds ? duration(sum.seconds) : "0:00", `Hôm nay ${duration(today?.seconds ?? 0)}`),
        kpi("file", "Tệp đã xuất", num(sum.files), `Hôm nay ${num(today?.files ?? 0)}`),
        kpi("edit", "Ký tự đã đọc", num(sum.chars), `Hôm nay ${num(today?.chars ?? 0)}`),
        kpi("clock", "Tốc độ đọc", sum.renderSeconds ? `${dec(sum.seconds / sum.renderSeconds)}×` : "Chưa đo",
          clones ? `${clones} giọng của bạn` : "Chưa có giọng clone",
          details("Tốc độ đọc", () => h("p", {}, "Số giây âm thanh làm được trong mỗi giây chạy máy, không tính lúc nạp giọng. Trên 1× là nhanh hơn thời gian thực.")))),
      milestones(sum.seconds / 60),
      h("div", { class: "home-grid" }, chart(),
        h("section", { class: "card flush" },
          h("div", { class: "row between inset" }, h("h2", {}, "Gần đây"), button("Xem tất cả", null, () => go("tasks"), "link")),
          recent.length ? recent.map((t) => taskRow(t, { compact: true })) : empty("tasks", "Chưa có bản đọc", "Dán một đoạn văn bản để bắt đầu.", button("Tạo giọng nói", "speak", () => go("text"))))));
  }

  subscribe((event) => {
    if (event.type === "task" && event.task.status === "done") {
      // Totals are written just after the task is marked done.
      setTimeout(() => void attempt(async () => {
        app.days = await api.days();
        paint();
      }), 300);
    } else if (event.type === "task" || event.type === "progress" || event.type === "loading") {
      if (!el.hidden) paint();
    }
  });
  tasksChanged.add(paint);
  paint();
  return { el, show: paint };
}

/** Shown until every voice engine is installed. `main.ts` reopens the pages after that. */
export function installCard() {
  const both = h("input", { type: "checkbox", class: "check", checked: true });
  const english = h("input", { type: "checkbox", class: "check", checked: true });
  const status = h("small", { class: "muted tabular" });
  const bar = h("i", {});
  const track = h("div", { class: "bar", hidden: true }, bar);
  const go = button("Tải và cài", "save", () => {
    if (!both.checked && !english.checked) return;
    setDownload({ bytes: 0, total: 0 });
    running(true);
    void api.install(both.checked && !app.vietnamese.installed, english.checked && !app.english.installed);
  }, "primary");
  const cancel = button("Tạm dừng", "stop", () => void api.cancelInstall());
  const running = (on: boolean) => {
    go.hidden = on;
    cancel.hidden = track.hidden = !on;
    both.disabled = english.disabled = on;
    if (on) paint();
  };
  const paint = () => {
    const { bytes: done, total } = download ?? { bytes: 0, total: 0 };
    bar.style.width = `${total ? (done / total) * 100 : 0}%`;
    status.textContent = total ? `${bytes(done)} / ${bytes(total)}` : "Đang bắt đầu tải…";
  };
  const line = (box: HTMLElement, name: string, text: string, engine: { installed: boolean; bytes: number }) =>
    h("label", { class: "engine" }, engine.installed ? icon("check") : box,
      h("span", {}, h("strong", {}, name), h("small", {}, text)),
      h("span", { class: "muted tabular" }, engine.installed ? "Đã cài" : bytes(engine.bytes)));
  const el = h("section", { class: "card install" },
    h("h2", {}, "Bộ giọng đọc"),
    h("p", { class: "muted" }, "Tải một lần, sau đó đọc không cần mạng."),
    line(both, "Tiếng Việt và clone giọng", "Đọc tiếng Việt, câu lẫn tiếng Anh và giọng clone", app.vietnamese),
    line(english, "Tiếng Anh bản xứ", "19 giọng đọc văn bản tiếng Anh", app.english),
    track,
    h("div", { class: "row between" }, status, h("div", { class: "row" }, cancel, go)));
  // A page drawn again during the download has to pick it up.
  running(!!download);
  const stop = subscribe((event) => {
    if (event.type === "install") running(true);
    else if (event.type === "installed") status.textContent = "Đang mở bộ đọc…";
    else if (event.type === "installFailed") {
      running(false);
      status.textContent = `Chưa tải xong, bấm tải lại để tiếp tục. ${event.message}`;
    }
    if (!el.isConnected) stop();
  });
  return el;
}

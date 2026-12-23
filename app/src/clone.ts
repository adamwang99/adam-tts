// The voice library page and the cloning page.
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorText, type Cleaning, type Gender, type Report, type Voice } from "./api";
import { refreshAvatar } from "./avatars";
import { play, playControl } from "./player";
import { app, subscribe } from "./state";
import {
  attempt, button, confirmDialog, dec, details, dialog, duration, empty, field, h, icon, iconButton, segmented, select,
  toast,
} from "./ui";
import { offerPro } from "./upgrade";
import { voiceList } from "./voices";

// ---- library ----

export function voicesPage(use: (id: string) => void, startClone: () => void) {
  const list = voiceList({
    actions: (v) => [
      ...(v.kind === "clone" ? [
        iconButton("Sửa tên", "edit", () => renameVoice(v, list.paint)),
        iconButton("Xoá giọng", "trash", () => void remove(v)),
      ] : []),
      iconButton("Dùng giọng này", "speak", () => use(v.id)),
    ],
  });

  async function remove(v: Voice) {
    if (!(await confirmDialog("Xoá giọng", `Xoá “${v.name}” và đoạn mẫu của giọng này? Không khôi phục được.`, "Xoá"))) return;
    if (!(await attempt(() => api.removeVoice(v.id)))) return;
    app.voices = app.voices.filter((other) => other.id !== v.id);
    delete app.avatars[v.id];
    list.paint();
  }

  subscribe((event) => {
    if (event.type === "cloned") list.paint();
  });
  const credits = () => h("div", {},
    h("p", {}, "Giọng đọc cả tiếng Việt và tiếng Anh: clone từ mẫu do tình nguyện viên hiến cho dự án Unmute Voice Donation của Kyutai, giấy phép CC0, dùng thương mại được. Tên trong app do chúng tôi đặt."),
    h("details", {}, h("summary", {}, "Tên mẫu gốc của từng giọng"),
      h("ul", {}, app.voices.filter((v) => v.kind === "donated").map((v) => h("li", {}, `${v.name}: ${v.credit}`)))),
    h("p", {}, "Giọng tiếng Anh do Kyutai phát hành, dùng thương mại được khi ghi nguồn:"),
    h("ul", {}, app.voices.filter((v) => v.kind === "english").map((v) => h("li", {}, `${v.name}: ${v.credit} (${v.licence})`))),
    h("p", {}, "Hình đại diện: Toon Head của Johan Melin (CC BY 4.0, có đổi màu), Avataaars của Pablo Stanley, Fluent Emoji của Microsoft (MIT)."));
  const el = h("div", { class: "page" },
    h("header", { class: "page-head" }, h("h1", {}, "Thư viện giọng"), h("div", { class: "row" },
      details("Nguồn giọng", credits), button("Clone giọng mới", "clone", startClone, "primary"))),
    app.voices.some((v) => v.kind === "trial") &&
      h("p", { class: "notice" }, "Các giọng trong nhóm Dùng thử chỉ để thử: người đọc gốc chưa cấp quyền bằng văn bản. Video bán hàng nên dùng giọng clone của chính bạn."),
    h("section", { class: "card" }, list.el));
  return { el, show: list.paint };
}

function renameVoice(v: Voice, done: () => void) {
  const name = h("input", { type: "text", value: v.name, maxLength: 60 });
  const description = h("input", { type: "text", value: v.description, maxLength: 120 });
  let gender = v.gender;
  const d = dialog("Sửa giọng", [
    field("Tên giọng", name),
    field("Giới tính", select<Gender>(gender, GENDERS, (g) => (gender = g))),
    field("Mô tả", description),
    h("div", { class: "actions" }, button("Lưu", "check", () => void attempt(async () => {
      await api.renameVoice(v.id, name.value, gender, description.value);
      Object.assign(v, { name: name.value.trim(), gender, description: description.value });
      refreshAvatar(v.id);
      d.close();
      done();
    }), "primary")),
  ]);
}

const GENDERS: [Gender, string][] = [["female", "Nữ"], ["male", "Nam"], ["", "Không ghi"]];

// ---- cloning ----

const ISSUES: Record<string, string> = {
  tooShort: "Quá ít tiếng nói. Cần ít nhất 3 giây, tốt nhất 8 giây",
  shortish: "Hơi ngắn. Mẫu 8 giây cho giọng giống hơn",
  noisy: "Nhiều tiếng ồn nền. Nên thu lại ở phòng yên tĩnh",
  someNoise: "Có chút tiếng ồn, app sẽ lọc bớt",
  clipped: "Tiếng bị vỡ do thu quá to",
  quiet: "Tiếng nhỏ, app sẽ nâng lên",
  lowRate: "Chất lượng thu thấp (dưới 16 kHz)",
};

const BASES = [
  ["self", "Đây là giọng của tôi"],
  ["permission", "Chủ giọng đã đồng ý cho tôi dùng"],
  ["licence", "Giọng có giấy phép cho phép clone"],
] as const;

const STATEMENT = "Tôi có quyền dùng giọng này và tự chịu trách nhiệm về nội dung tạo ra. Tôi không dùng để giả mạo hay lừa đảo.";
const READING = "Xin chào, hôm nay trời rất đẹp. Tôi đang đọc một đoạn ngắn để ghi lại giọng nói của mình, với tốc độ tự nhiên như khi trò chuyện với bạn bè.";

/** Decode any recording the browser made and pack it as 16-bit mono WAV. */
async function toWav(blob: Blob): Promise<Uint8Array> {
  const context = new AudioContext();
  try {
    const audio = await context.decodeAudioData(await blob.arrayBuffer());
    const samples = audio.getChannelData(0);
    const view = new DataView(new ArrayBuffer(44 + samples.length * 2));
    const text = (at: number, s: string) => [...s].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
    text(0, "RIFF");
    view.setUint32(4, 36 + samples.length * 2, true);
    text(8, "WAVEfmt ");
    view.setUint32(16, 16, true);
    view.setUint16(20, 1, true);
    view.setUint16(22, 1, true);
    view.setUint32(24, audio.sampleRate, true);
    view.setUint32(28, audio.sampleRate * 2, true);
    view.setUint16(32, 2, true);
    view.setUint16(34, 16, true);
    text(36, "data");
    view.setUint32(40, samples.length * 2, true);
    samples.forEach((s, i) => view.setInt16(44 + i * 2, Math.max(-1, Math.min(1, s)) * 32767, true));
    return new Uint8Array(view.buffer);
  } finally {
    await context.close();
  }
}

export function clonePage(use: (id: string) => void) {
  let path = "";
  let report: Report | null = null;
  let cleaning: Cleaning = "light";
  let start = 0;
  let basis = "";
  let gender: Gender = "female";
  let prepared: { path: string; take: number } | null = null;
  let takes = 0;
  let busy = false;

  // Step 1: the sample.
  const record = button("Ghi âm", "clone", () => void toggleRecording());
  const recordClock = h("span", { class: "muted tabular" });
  const sampleInfo = h("div", {});
  let recorder: MediaRecorder | null = null;

  async function toggleRecording() {
    if (recorder) {
      recorder.stop();
      return;
    }
    let stream: MediaStream;
    try {
      // The raw sound is kept; cleaning is done later and can be turned off.
      stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false, channelCount: 1 } });
    } catch {
      toast("Không mở được micro. Hãy cắm micro và cho phép app dùng micro trong Cài đặt Windows", "error");
      return;
    }
    const parts: Blob[] = [];
    const active = new MediaRecorder(stream);
    recorder = active;
    const began = Date.now();
    const timer = setInterval(() => {
      const seconds = (Date.now() - began) / 1000;
      recordClock.textContent = duration(seconds);
      if (seconds >= 60) active.stop();
    }, 200);
    active.ondataavailable = (e) => parts.push(e.data);
    active.onstop = () => {
      clearInterval(timer);
      stream.getTracks().forEach((t) => t.stop());
      recorder = null;
      recordClock.textContent = "";
      record.querySelector("span")!.textContent = "Ghi âm";
      record.classList.remove("danger");
      void attempt(async () => load(await api.saveRecording(await toWav(new Blob(parts)))));
    };
    active.start();
    record.querySelector("span")!.textContent = "Dừng ghi";
    record.classList.add("danger");
  }

  async function pickFile() {
    const picked = await open({ filters: [{ name: "Âm thanh", extensions: ["wav", "mp3", "m4a", "flac", "ogg"] }] });
    if (picked) await attempt(() => load(picked));
  }

  async function load(next: string) {
    const found = await api.analyzeSample(next);
    path = next;
    report = found;
    start = found.bestStart;
    cleaning = found.suggested;
    prepared = null;
    takes += 1;
    paint();
  }

  // Step 2: which part, and how clean.
  const step2 = h("section", { class: "card", hidden: true });

  function paintStep2() {
    const r = report;
    step2.hidden = !r;
    if (!r) return;
    const length = Math.min(8, r.seconds);
    const bars = h("div", { class: "sample-wave", title: "Bấm để chọn đoạn khác", onclick: (e: MouseEvent) => {
      const box = bars.getBoundingClientRect();
      start = Math.max(0, Math.min(r.seconds - length, ((e.clientX - box.left) / box.width) * r.seconds - length / 2));
      changed();
      region();
    } }, h("i", { class: "region" }), r.peaks.filter((_, i) => i % 2 === 0).map((p) => h("b", { style: `height:${Math.max(4, Math.min(100, p * 110))}%` })));
    const region = () => {
      const mark = bars.querySelector<HTMLElement>(".region")!;
      mark.style.left = `${(start / r.seconds) * 100}%`;
      mark.style.width = `${(length / r.seconds) * 100}%`;
    };
    region();
    const grade = r.score >= 80 ? "good" : r.score >= 55 ? "fair" : "poor";
    step2.replaceChildren(
      h("div", { class: "row between" }, h("h2", {}, "2. Kiểm tra mẫu"),
        h("span", { class: `badge ${grade}` }, `Chất lượng ${r.score}/100`),
      ),
      bars,
      ...(r.issues.length ? [h("ul", { class: "issues" }, r.issues.map((i) => h("li", {}, ISSUES[i] ?? i)))] : [h("p", { class: "muted" }, "Mẫu sạch và đủ dài.")]),
      h("div", { class: "row wrap" },
        h("div", { class: "field" },
          h("span", { class: "label" }, "Lọc tiếng ồn", details("Lọc tiếng ồn", () => h("div", {},
            h("p", {}, `Dài ${dec(r.seconds)} giây, có ${dec(r.speechSeconds)} giây tiếng nói, tiếng nói to hơn nền ${dec(r.snrDb)} dB.`),
            h("p", {}, "Lọc mạnh quá làm giọng mỏng đi. Hãy nghe so sánh trước khi chọn.")))),
          segmented<Cleaning>(cleaning, [["off", "Không"], ["light", "Nhẹ"], ["medium", "Vừa"], ["strong", "Mạnh"]], (c) => { cleaning = c; changed(); }).el),
        playControl(() => `sample:${takes}`, () => play(`sample:${takes}`, path, "Mẫu gốc", takes), "Nghe mẫu gốc"),
        h("small", { class: "muted" }, "Gốc"),
        playControl(() => `prepared:${prepared?.take}`, listenPrepared, "Nghe bản sẽ dùng"),
        h("small", { class: "muted" }, "Bản sẽ dùng")));
  }

  function changed() {
    prepared = null;
  }

  async function prepare(): Promise<boolean> {
    if (prepared) return true;
    busy = true;
    paintSave();
    const done = new Promise<boolean>((resolve) => {
      const stop = subscribe((event) => {
        if (event.type === "clonePrepared") {
          takes += 1;
          prepared = { path: event.path, take: takes };
        } else if (event.type === "cloneFailed") {
          toast(errorText(event.message), "error");
        } else return;
        stop();
        resolve(event.type === "clonePrepared");
      });
    });
    const ok = (await attempt(() => api.prepareClone(path, start, cleaning))) && (await done);
    busy = false;
    paintSave();
    return ok;
  }

  async function listenPrepared() {
    if ((await prepare()) && prepared) await play(`prepared:${prepared.take}`, prepared.path, "Bản sẽ dùng để clone", prepared.take);
  }

  // Step 3: name and consent.
  const name = h("input", { type: "text", placeholder: "Ví dụ: Giọng đọc của tôi", maxLength: 60, oninput: () => paintSave() });
  const description = h("input", { type: "text", placeholder: "Ấm, kể chuyện…", maxLength: 120 });
  const agree = h("input", { type: "checkbox", class: "check", onchange: () => paintSave() });
  const create = button("Tạo giọng", "check", () => void enroll(), "primary");
  const step3 = h("section", { class: "card", hidden: true },
    h("h2", {}, "3. Đặt tên và xác nhận quyền"),
    h("div", { class: "row wrap grow" }, field("Tên giọng", name),
      field("Giới tính", select<Gender>(gender, GENDERS, (g) => (gender = g))), field("Mô tả", description)),
    h("div", { class: "choices" }, BASES.map(([key, text]) =>
      h("label", {}, h("input", { type: "radio", name: "basis", onchange: () => { basis = key; paintSave(); } }), text))),
    h("label", { class: "consent" }, agree, h("span", {}, STATEMENT)),
    h("div", { class: "actions" }, create));

  function paintSave() {
    create.disabled = busy || !name.value.trim() || !basis || !agree.checked;
    create.querySelector("span")!.textContent = busy ? "Đang xử lý…" : "Tạo giọng";
  }

  async function enroll() {
    if (!(await prepare())) return;
    busy = true;
    paintSave();
    const stop = subscribe((event) => {
      if (event.type !== "cloned" && event.type !== "cloneFailed") return;
      stop();
      busy = false;
      if (event.type === "cloneFailed") {
        toast(errorText(event.message), "error");
        paintSave();
        return;
      }
      toast(`Đã tạo giọng “${event.voice.name}”`);
      reset();
      use(event.voice.id);
    });
    const request = { name: name.value.trim(), gender, description: description.value, cleaning, basis, statement: STATEMENT };
    if (!(await attempt(() => api.enrollVoice(request)))) {
      stop();
      busy = false;
      paintSave();
    }
  }

  function reset() {
    path = "";
    report = prepared = null;
    name.value = description.value = "";
    agree.checked = false;
    paint();
  }

  function paint() {
    sampleInfo.replaceChildren(report
      ? h("p", { class: "row" }, icon("check"), `${path.split(/[\\/]/).pop()} · ${duration(report.seconds)}`)
      : h("p", { class: "muted" }, "WAV, MP3, M4A, FLAC hoặc OGG. Chỉ một người nói, không nhạc nền."));
    step3.hidden = !report;
    paintStep2();
    paintSave();
  }

  paint();
  const steps = h("div", { class: "stack" },
    h("section", { class: "card" },
      h("h2", {}, "1. Giọng mẫu"),
      h("p", {}, "Đọc tự nhiên khoảng 8 đến 15 giây, ví dụ:"),
      h("blockquote", {}, READING),
      h("div", { class: "row wrap" }, record, recordClock, button("Chọn tệp có sẵn", "file", () => void pickFile())),
      sampleInfo),
    step2, step3);
  const full = h("section", { class: "card" }, empty("clone", "Bản miễn phí giữ một giọng clone",
    "Muốn tạo giọng khác, hãy xoá giọng cũ trong Thư viện giọng.", button("Xem bản Pro", null, () => offerPro("PRO_CLONE"))));
  const checkRoom = () => {
    full.hidden = app.pro || app.voices.filter((v) => v.kind === "clone").length < app.freeClones;
    steps.hidden = !full.hidden;
  };
  checkRoom();

  const ready = app.vietnamese.installed;
  const el = h("div", { class: "page narrow" },
    h("header", { class: "page-head" }, h("h1", {}, "Clone giọng")),
    !ready
      ? h("section", { class: "card" }, empty("clone", "Cần bộ giọng tiếng Việt", "Tải bộ giọng tiếng Việt trong Cài đặt để clone giọng."))
      : [full, steps]);
  return { el, show: checkRoom };
}

// Dialogue between characters, edited as blocks or as plain text.
import { api, type ScriptLine } from "./api";
import {
  character, characterChip, editCharacter, emotionLabel, emotionSelect, ensureCast, fromScript, isReady, NARRATOR,
  reportUnknown, sameName, toBlocks, toScript, type Line,
} from "./cast";
import { estimate, openDocuments, recall, remember, results, soundPicker } from "./compose";
import { optionsPanel } from "./options";
import { app, saveSettings, voice } from "./state";
import { attempt, button, details, dialog, empty, h, iconButton, num, segmented, select, toast } from "./ui";

type Mode = "blocks" | "text";

const SAMPLE = `@${NARRATOR}: Tối muộn, hai anh em còn thức.
@Lan: Anh ơi, con mèo đâu rồi?
@Minh (nói thầm): Nhỏ thôi, nó vừa mới ngủ.
@Lan (chậm rãi): Vậy mình đi nhẹ ra ngoài nhé.`;

/** Drafts from before characters existed kept a voice in each block. */
function savedLines(): Line[] {
  const saved = recall<(Line & { voice?: string; speed?: number })[]>("script.lines", []);
  const cast = [...app.settings.cast];
  const lines = saved.map((l) => {
    if (l.who !== undefined) return { text: l.text, who: l.who, emotion: l.emotion ?? null };
    const name = voice(l.voice ?? "")?.name.replace(/[:：()[\]@]/g, " ").slice(0, 30).trim() ?? "";
    if (name && !cast.some((c) => sameName(c.name, name))) cast.push({ name, voice: l.voice ?? "", speed: 1 });
    return { text: l.text, who: name, emotion: null };
  });
  if (cast.length > app.settings.cast.length) saveSettings({ cast });
  return lines;
}

export function scriptPage() {
  const options = optionsPanel("script");
  const result = results();
  const lines = savedLines();
  let mode: Mode = "blocks";
  /** The line typed in last, where a sound is put. */
  let typing: HTMLTextAreaElement | null = null;

  const list = h("div", { class: "script-list" });
  const people = h("div", { class: "row wrap characters" });
  const hint = h("p", { class: "notice", hidden: true });
  const count = h("span", { class: "muted tabular nowrap" });
  const title = h("input", { type: "text", placeholder: "Tên kịch bản", value: recall("script.title", ""), oninput: () => remember("script.title", title.value) });
  const go = button("Tạo giọng nói", "speak", () => void create(), "primary");
  const add = button("Thêm khối", "plus", () => addLine());
  const area = h("textarea", {
    class: "editor", spellcheck: false, hidden: true, "aria-label": "Kịch bản", placeholder: "@Lan (nói thầm): Lời thoại…",
    oninput: () => paintCount(area.value.length),
    // Leaving the text shows its characters, ready to be given voices.
    onchange: () => void attempt(readArea),
    onkeydown: (e: KeyboardEvent) => {
      if (e.key === "Enter" && e.ctrlKey) void create();
    },
  });
  const modes = segmented<Mode>(mode, [["blocks", "Từng khối"], ["text", "Dạng chữ"]], (next) => void attempt(() => change(next)));

  function paintCount(chars: number) {
    count.textContent = `${lines.length} khối · ${num(chars)} ký tự · khoảng ${estimate(chars, app.settings.speed)}`;
    go.disabled = !chars;
  }

  function changed() {
    remember("script.lines", lines);
    paintCount(lines.reduce((sum, l) => sum + l.text.trim().length, 0));
    const waiting = [...new Set(lines.filter((l) => !isReady(l.emotion)).map((l) => emotionLabel(l.emotion)))];
    hint.hidden = !waiting.length;
    hint.textContent = `Các câu ${waiting.join(", ")} tạm đọc giọng thường, vì cần bộ đọc biểu cảm chưa có trong bản này.`;
  }

  function edit(name: string) {
    editCharacter(character(name) ?? null, options.value().voice, (before, after) => {
      for (const line of lines) if (before && sameName(line.who, before)) line.who = after;
      paint();
    });
  }

  function newCharacter(done: (name: string) => void) {
    editCharacter(null, options.value().voice, (_, name) => {
      done(name);
      paint();
    });
  }

  function paintPeople() {
    const used = app.settings.cast.filter((c) => lines.some((l) => sameName(l.who, c.name)));
    const others = app.settings.cast.filter((c) => !used.includes(c));
    people.replaceChildren(
      ...used.map((c) => characterChip(c, () => edit(c.name))),
      button("Thêm nhân vật", "plus", () => newCharacter(() => {}), "small"),
      ...(others.length ? [button(`Đã nhớ ${others.length} nhân vật khác`, null, () => {
        const d = dialog("Nhân vật đã nhớ", h("div", { class: "row wrap characters" }, others.map((c) => characterChip(c, () => {
          d.close();
          edit(c.name);
        }))));
      }, "link")] : []));
  }

  function row(line: Line, index: number) {
    const move = (by: number) => {
      lines.splice(index, 1);
      lines.splice(index + by, 0, line);
      paint();
    };
    const text = h("textarea", {
      rows: Math.min(8, Math.ceil(line.text.length / 80) + 1), placeholder: "Lời thoại…", "aria-label": `Khối ${index + 1}`,
      onfocus: () => (typing = text),
      oninput: () => {
        line.text = text.value;
        changed();
      },
    }, line.text);
    const up = iconButton("Đưa lên", "up", () => move(-1));
    const down = iconButton("Đưa xuống", "down", () => move(1));
    up.disabled = index === 0;
    down.disabled = index === lines.length - 1;
    const NEW = "\n";
    const who = select(line.who, [["", NARRATOR], ...app.settings.cast.map((c): [string, string] => [c.name, c.name]), [NEW, "Nhân vật mới…"]], (name) => {
      if (name === NEW) {
        who.value = line.who;
        newCharacter((made) => (line.who = made));
        return;
      }
      line.who = name;
      paintPeople();
      changed();
    });
    who.setAttribute("aria-label", "Người nói");
    return h("div", { class: "edit-block" },
      h("span", { class: "index" }, index + 1), text,
      h("div", { class: "edit-tools" }, who, emotionSelect(line.emotion, (emotion) => { line.emotion = emotion; changed(); }),
        h("div", { class: "row" }, up, down, iconButton("Xoá khối", "trash", () => { lines.splice(index, 1); paint(); }))));
  }

  function paint() {
    paintPeople();
    if (mode === "blocks") {
      list.replaceChildren(...(lines.length ? lines.map(row) : [empty("script", "Kịch bản trống", "Thêm từng khối, hoặc chuyển sang Dạng chữ để gõ cả cuộc thoại.", button("Dùng kịch bản mẫu", "script", () => void attempt(() => read(SAMPLE))))]));
    } else {
      area.value = toScript(lines);
    }
    changed();
  }

  function addLine() {
    // A dialogue usually goes back to the speaker before last.
    lines.push({ text: "", who: (lines.at(-2) ?? lines.at(-1))?.who ?? "", emotion: null });
    paint();
    list.querySelector<HTMLTextAreaElement>(".edit-block:last-child textarea")?.focus();
  }

  function take(found: ScriptLine[]) {
    const added = ensureCast(found.map((l) => l.name ?? ""), options.value().voice);
    lines.push(...fromScript(found));
    return added;
  }

  async function read(source: string) {
    const found = await api.parseScript(source);
    const added = take(found);
    paint();
    reportUnknown(found);
    if (added) toast(`Đã chọn giọng cho ${added} nhân vật mới. Bấm vào tên để đổi`);
  }

  /** Make the blocks match what was typed. */
  async function readArea() {
    const source = area.value;
    const found = await api.parseScript(source);
    lines.length = 0;
    take(found);
    paintPeople();
    changed();
    return found;
  }

  async function change(next: Mode) {
    if (mode === "text" && next !== "text") reportUnknown(await readArea());
    mode = next;
    list.hidden = mode === "text";
    add.hidden = mode === "text";
    area.hidden = mode === "blocks";
    paint();
    if (mode === "text") area.focus();
  }

  async function create() {
    if (mode === "text" && !(await attempt(async () => reportUnknown(await readArea())))) return;
    const o = options.value();
    const blocks = toBlocks(lines, o);
    if (!blocks.length) return;
    go.disabled = true;
    await result.create({ title: title.value, kind: "script", blocks, tuning: o.tuning, englishVoice: o.englishVoice, format: o.format, subtitles: o.subtitles });
    changed();
  }

  paint();
  const el = h("div", { class: "page" },
    h("header", { class: "page-head" }, h("h1", {}, "Kịch bản nhiều giọng"), modes.el),
    h("div", { class: "split" },
      h("div", { class: "stack" },
        h("section", { class: "card" },
          h("div", { class: "row wrap tools" }, title,
            button("Nhập kịch bản", "file", () => void attempt(async () => {
              for (const d of await openDocuments()) await read(d.text);
            })),
            button("Dán", "plus", () => void attempt(async () => read(await navigator.clipboard.readText()))),
            soundPicker(() => (mode === "text" ? area : typing?.isConnected ? typing : null)),
            details("Cách viết kịch bản", () => [
              h("pre", {}, SAMPLE),
              h("ul", {},
                h("li", {}, "Dòng không ghi tên là lời của người vừa nói."),
                h("li", {}, "Biểu cảm đặt trong ngoặc sau tên. Chậm rãi và nói thầm dùng được ngay."),
                h("li", {}, "[cười], [thở dài], [hắng giọng] trong lời thoại thêm tiếng thật vào giọng Việt."),
                h("li", {}, "Suỵt ở đầu câu thành tiếng hơi gió. Gõ suyyyt để kéo dài."),
                h("li", {}, "App nhớ giọng của từng nhân vật cho lần sau."))])),
          people, list, area, hint,
          h("div", { class: "row between" },
            h("div", { class: "row" }, add, count,
              button("Xoá hết", null, () => { lines.length = 0; paint(); }, "link")), go)),
        result.el),
      options.el));
  return { el };
}

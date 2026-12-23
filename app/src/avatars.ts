// The picture of each voice: a drawing from the app, or the user's own photo.
import { api, type Voice } from "./api";
import { app, voice } from "./state";
import { attempt, button, dialog, h, segmented, toast } from "./ui";

const MAX_FILE_BYTES = 5 * 1024 * 1024;
const SIDE = 256;
/** About 45 KB, plenty for this size; the Rust side refuses much larger ones. */
const MAX_PHOTO_CHARS = 60_000;
const PER_GENDER = 24;

type Side = "f" | "m";

const drawing = (side: Side, n: number) => `${side}${String(n).padStart(2, "0")}`;
/** The folder holds three styles of eight in a row; mixing them keeps neighbours apart. */
const ORDER = Array.from({ length: PER_GENDER }, (_, i) => [8, 0, 16][i % 3] + Math.floor(i / 3) + 1);

function defaultPicture(v: Voice): string {
  const hash = [...v.id].reduce((sum, c) => (sum * 31 + c.charCodeAt(0)) >>> 0, 7);
  const side: Side = v.gender ? (v.gender === "male" ? "m" : "f") : hash % 2 ? "m" : "f";
  // Built-in voices take turns, so no two look alike until the drawings run out.
  const donated = v.kind === "donated";
  const at = v.kind === "clone" ? hash >>> 1 : app.voices.filter((o) => o.kind !== "clone" && (o.kind === "donated") === donated && o.gender === v.gender).indexOf(v);
  return drawing(side, ORDER[at % PER_GENDER]);
}

const source = (picture: string) => (picture.startsWith("data:") ? picture : `/avatars/${picture}.svg`);
const pictureOf = (v: Voice) => app.avatars[v.id] ?? defaultPicture(v);

export function avatar(v: Voice | undefined) {
  if (!v) return h("span", { class: "avatar", "aria-hidden": "true" }, "?");
  return h("img", { class: "avatar", src: source(pictureOf(v)), alt: "", draggable: false, "data-voice": v.id });
}

/** Repaint a voice wherever it is on screen. */
export function refreshAvatar(id: string) {
  const v = voice(id);
  if (!v) return;
  for (const img of document.querySelectorAll<HTMLImageElement>("img.avatar")) {
    if (img.dataset.voice === id) img.src = source(pictureOf(v));
  }
}

async function setPicture(v: Voice, picture: string | null) {
  await api.setAvatar(v.id, picture);
  if (picture) app.avatars[v.id] = picture;
  else delete app.avatars[v.id];
  refreshAvatar(v.id);
}

/** Crop to a square, shrink and compress. The original file is not kept. */
async function compress(file: File): Promise<string> {
  if (file.size > MAX_FILE_BYTES) throw new Error("Ảnh lớn hơn 5 MB. Hãy chọn ảnh nhỏ hơn");
  const image = await createImageBitmap(file).catch(() => {
    throw new Error("Không đọc được ảnh này. Hãy dùng ảnh JPG, PNG hoặc WebP");
  });
  const side = Math.min(image.width, image.height);
  const canvas = h("canvas", { width: SIDE, height: SIDE });
  const context = canvas.getContext("2d");
  if (!context) throw new Error("Không xử lý được ảnh này");
  context.imageSmoothingQuality = "high";
  // In a tall portrait the face sits above the middle.
  context.drawImage(image, (image.width - side) / 2, (image.height - side) / 4, side, side, 0, 0, SIDE, SIDE);
  image.close();
  for (let quality = 0.85; ; quality -= 0.15) {
    const photo = canvas.toDataURL("image/webp", quality);
    if (photo.length <= MAX_PHOTO_CHARS || quality < 0.3) return photo;
  }
}

function editAvatar(v: Voice) {
  const choose = (picture: string | null) => void attempt(() => setPicture(v, picture)).then((ok) => ok && d.close());
  const input = h("input", {
    type: "file", accept: "image/jpeg,image/png,image/webp", hidden: true,
    onchange: () => {
      const file = input.files?.[0];
      // So the same file can be picked again after an error.
      input.value = "";
      if (!file) return;
      void attempt(async () => {
        await setPicture(v, await compress(file));
        d.close();
        toast("Đã đổi ảnh");
      });
    },
  });
  const grid = h("div", { class: "avatar-grid" });
  const paint = (side: Side) =>
    grid.replaceChildren(...ORDER.map((n) => {
      const id = drawing(side, n);
      const label = `Hình ${side === "f" ? "nữ" : "nam"} ${n}`;
      return h("button", { type: "button", title: label, "aria-label": label, "aria-pressed": String(pictureOf(v) === id), onclick: () => choose(id) },
        h("img", { class: "avatar", src: source(id), alt: "", draggable: false }));
    }));
  const side: Side = pictureOf(v).startsWith("m") || (!/^[fm]/.test(pictureOf(v)) && v.gender === "male") ? "m" : "f";
  paint(side);
  const d = dialog(`Hình của ${v.name}`, [
    h("div", { class: "avatar-now" }, avatar(v),
      h("div", { class: "field" },
        h("div", { class: "row wrap" }, button("Tải ảnh lên", "plus", () => input.click(), "primary"),
          app.avatars[v.id] && button("Về mặc định", "redo", () => choose(null)), input),
        h("small", {}, "JPG, PNG hoặc WebP, tối đa 5 MB. App tự cắt vuông và nén nhỏ."))),
    segmented<Side>(side, [["f", "Nữ"], ["m", "Nam"]], paint).el,
    grid,
  ]);
}

export function avatarButton(v: Voice) {
  const label = `Đổi hình của ${v.name}`;
  return h("button", { class: "avatar-button", type: "button", title: label, "aria-label": label, onclick: () => editAvatar(v) }, avatar(v));
}

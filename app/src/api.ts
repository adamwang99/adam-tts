// Typed bridge to the Rust side.
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { reasonIn, reasonText } from "./upgrade";

export type Gender = "male" | "female" | "";
export type Cleaning = "off" | "light" | "medium" | "strong";
export type Format = "wav" | "mp3" | "m4a";
export type Loudness = "keep" | "podcast" | "video";
export type TaskKind = "text" | "script" | "srt";
export type Status = "queued" | "running" | "done" | "failed" | "cancelled";

/** What a voice may suit, picked from its measurements. */
export type Work = "story" | "news" | "ads" | "blog";

export interface Voice {
  id: string;
  code: string;
  name: string;
  kind: "clone" | "donated" | "trial" | "english";
  gender: Gender;
  region: string;
  accent: "" | "england" | "usa" | "scotland" | "canada";
  /** "22" from the source of an English voice, "27–30" judged by ear. */
  age: string;
  pitch: "" | "low" | "mid" | "high";
  tone: "" | "warm" | "bright";
  uses: Work[];
  description: string;
  licence: string;
  credit: string;
  createdAt: number;
}

export interface Tuning {
  temperature: number;
  sentencePause: number;
  paragraphPause: number;
  /** The language of the whole text; null tells it sentence by sentence. */
  lang: "vi" | "en" | null;
}

export interface Cue {
  startMs: number;
  endMs: number;
  text: string;
}

export type Emotion = "slow" | "whisper" | "happy" | "excited" | "angry" | "tired" | "breathless" | "afraid";

export interface Character {
  name: string;
  voice: string;
  speed: number;
}

export interface NewBlock {
  text: string;
  voice: string;
  speed: number;
  pauseMs: number;
  speaker?: string;
  emotion?: Emotion | null;
  startMs?: number;
  endMs?: number;
}

export interface Block extends NewBlock {
  voiceName: string;
  done: boolean;
  take: number;
  seconds: number;
  /** The reading before the current one, if the block was read again. */
  previous?: { text: string; voice: string; voiceName: string; speed: number; emotion: Emotion | null; seconds: number };
}

export interface Task {
  id: string;
  title: string;
  kind: TaskKind;
  status: Status;
  createdAt: number;
  finishedAt: number;
  blocks: Block[];
  format: Format;
  subtitles: boolean;
  chars: number;
  seconds: number;
  renderSeconds: number;
  output: string | null;
  error: string | null;
  lateCues: number;
}

export interface NewTask {
  title: string;
  kind: TaskKind;
  blocks: NewBlock[];
  tuning: Tuning;
  englishVoice: string | null;
  format: Format;
  subtitles: boolean;
}

export interface Settings {
  outputDir: string | null;
  workers: number;
  threads: number;
  precision: "auto" | "int8" | "fp32";
  format: Format;
  kbps: number;
  loudness: Loudness;
  subtitles: boolean;
  maxFit: number;
  lastVoice: string;
  favorites: string[];
  tuning: Tuning;
  speed: number;
  acceptedTerms: boolean;
  cast: Character[];
  checkUpdates: boolean;
  keepAwake: boolean;
}

export interface Entry {
  from: string;
  to: string;
  matchCase: boolean;
}

export interface Day {
  seconds: number;
  chars: number;
  files: number;
  renderSeconds: number;
}

export interface Engine {
  installed: boolean;
  bytes: number;
}

export interface Boot {
  version: string;
  pro: boolean;
  /** The longest file the free edition makes, in seconds. */
  freeSeconds: number;
  freeClones: number;
  vietnamese: Engine;
  english: Engine;
  settings: Settings;
  dictionary: Entry[];
  voices: Voice[];
  tasks: Task[];
  days: Record<string, Day>;
  /** Pictures the user chose, by voice. */
  avatars: Record<string, string>;
  outputDir: string;
  dataDir: string;
  precision: string;
  cores: number;
}

export interface Report {
  seconds: number;
  speechSeconds: number;
  sampleRate: number;
  noiseDb: number;
  snrDb: number;
  clippedPercent: number;
  bestStart: number;
  bestSeconds: number;
  score: number;
  issues: string[];
  suggested: Cleaning;
  peaks: number[];
}

export interface Machine {
  cpuPercent: number;
  memoryUsed: number;
  memoryTotal: number;
  appMemory: number;
  diskFree: number;
}

export interface NewVersion {
  version: string;
  notes: string;
  /** False for a portable copy, which has no installer to replace it. */
  installable: boolean;
}

/** What an export holds, or what an import or a restore added. */
export interface Summary {
  projects: number;
  voices: number;
  favorites: number;
  words: number;
}

/** Data of an earlier copy found somewhere else. */
export interface OldData {
  path: string;
  /** In the private folder of a packaged app, beside a portable copy, or picked. */
  place: "packaged" | "portable" | "chosen";
  owner: string;
  projects: number;
  voices: number;
  favorites: number;
  models: boolean;
  bytes: number;
}

export interface CloneRequest {
  name: string;
  gender: Gender;
  description: string;
  cleaning: Cleaning;
  basis: string;
  statement: string;
}

export type StudioEvent =
  | { type: "task"; task: Task }
  | { type: "loading"; task: string }
  | { type: "progress"; task: string; done: number; total: number }
  | { type: "audition"; voice: string; path: string }
  | { type: "auditionFailed"; voice: string; message: string }
  | { type: "clonePrepared"; path: string; seconds: number }
  | { type: "cloned"; voice: Voice }
  | { type: "cloneFailed"; message: string }
  | { type: "install"; bytes: number; total: number }
  | { type: "installed" }
  | { type: "installFailed"; message: string }
  | { type: "idle" };

export const api = {
  boot: () => invoke<Boot>("boot"),
  days: () => invoke<Record<string, Day>>("days"),
  setSettings: (settings: Settings) => invoke<void>("set_settings", { settings }),
  setDictionary: (entries: Entry[]) => invoke<void>("set_dictionary", { entries }),
  install: (vietnamese: boolean, english: boolean) => invoke<void>("install", { vietnamese, english }),
  cancelInstall: () => invoke<void>("cancel_install"),
  createTask: (request: NewTask) => invoke<string[]>("create_task", { request }),
  cancelTask: (id: string) => invoke<void>("cancel_task", { id }),
  resumeTask: (id: string) => invoke<void>("resume_task", { id }),
  regenerate: (id: string, index: number, text: string, voice: string, speed: number, emotion: Emotion | null) =>
    invoke<void>("regenerate", { id, index, text, voice, speed, emotion }),
  usePrevious: (id: string, index: number) => invoke<void>("use_previous", { id, index }),
  deleteTasks: (ids: string[], files: boolean) => invoke<void>("delete_tasks", { ids, files }),
  exportTask: (id: string, path: string) => invoke<void>("export_task", { id, path }),
  cleanCache: () => invoke<number>("clean_cache"),
  waveform: (path: string, bins: number) => invoke<number[]>("waveform", { path, bins }),
  blockPath: (id: string, index: number, previous = false) => invoke<string>("block_path", { id, index, previous }),
  voices: () => invoke<Voice[]>("voices"),
  audition: (voice: string) => invoke<void>("audition", { voice }),
  removeVoice: (id: string) => invoke<void>("remove_voice", { id }),
  setAvatar: (voice: string, picture: string | null) => invoke<void>("set_avatar", { voice, picture }),
  renameVoice: (id: string, name: string, gender: Gender, description: string) =>
    invoke<void>("rename_voice", { id, name, gender, description }),
  analyzeSample: (path: string) => invoke<Report>("analyze_sample", { path }),
  saveRecording: (wav: Uint8Array) => invoke<string>("save_recording", wav),
  prepareClone: (path: string, start: number, cleaning: Cleaning) =>
    invoke<void>("prepare_clone", { path, start, cleaning }),
  enrollVoice: (request: CloneRequest) => invoke<void>("enroll_voice", { request }),
  readDocuments: (paths: string[]) => invoke<{ name: string; text: string }[]>("read_documents", { paths }),
  listDocuments: (folder: string) => invoke<string[]>("list_documents", { folder }),
  readSrt: (path: string) => invoke<Cue[]>("read_srt", { path }),
  detectLanguage: (text: string) => invoke<{ lang: "vi" | "en"; unaccented: boolean }>("detect_language", { text }),
  reveal: (path: string | null) => invoke<void>("reveal", { path }),
  openSite: (url: string) => invoke<void>("open_site", { url }),
  machine: () => invoke<Machine>("machine"),
  checkUpdate: () => invoke<NewVersion | null>("check_update"),
  downloadUpdate: () => invoke<void>("download_update"),
  installUpdate: () => invoke<void>("install_update"),
  findOldData: () => invoke<OldData[]>("find_old_data"),
  inspectOldData: (path: string) => invoke<OldData>("inspect_old_data", { path }),
  restoreOldData: (path: string) => invoke<Summary>("restore_old_data", { path }),
  keepOldData: (path: string) => invoke<void>("keep_old_data", { path }),
  removeOldData: (path: string) => invoke<void>("remove_old_data", { path }),
};

export const onRestoreProgress = (handler: (done: number, total: number) => void) =>
  listen<{ done: number; total: number }>("restore", (e) => handler(e.payload.done, e.payload.total));

export const onStudioEvent = (handler: (event: StudioEvent) => void) =>
  listen<StudioEvent>("studio", (e) => handler(e.payload));

/** A playable address; `version` changes when the file was rewritten. */
export const audioUrl = (path: string, version: number) => `${convertFileSrc(path)}?v=${version}`;

const MESSAGES: [string, string][] = [
  ["ENGLISH_VOICE_ONLY", "Giọng tiếng Anh không đọc được tiếng Việt. Hãy chọn giọng Việt hoặc giọng clone cho đoạn này"],
  ["NOTHING_TO_READ", "Chưa có nội dung để đọc"],
  ["VOICE_MISSING", "Chưa có giọng để đọc. Hãy chọn giọng, hoặc vào Clone giọng để thêm giọng của bạn"],
  ["BUSY", "Tác vụ đang chạy, hãy đợi xong rồi đọc lại đoạn"],
  ["NO_PREVIOUS", "Bản đọc trước của đoạn này không còn nữa"],
  ["STILL_WORKING", "App đang đọc hoặc đang tải. Hãy đợi xong rồi thử lại"],
  ["UPDATE_CHECK", "Chưa kiểm tra được bản mới. Hãy xem lại kết nối mạng"],
  ["UPDATE_DOWNLOAD", "Chưa cài được bản mới. App vẫn giữ bản đang dùng, hãy thử lại"],
  ["PASSWORDS_DIFFER", "Hai lần gõ mật khẩu chưa giống nhau"],
  ["SHORT_PASSWORD", "Mật khẩu cần ít nhất 8 ký tự"],
  ["WRONG_PASSWORD", "Sai mật khẩu, hoặc tệp đã bị sửa"],
  ["NOT_A_BACKUP", "Đây không phải tệp dữ liệu của Adam TTS"],
  ["DAMAGED_BACKUP", "Tệp dữ liệu bị hỏng. Máy này chưa bị thay đổi gì"],
  ["NO_OLD_DATA", "Thư mục này không có dữ liệu cũ của Adam TTS hay Chicken TTS"],
  ["THIS_IS_CURRENT_DATA", "Đây là dữ liệu app đang dùng, không phải bản cũ"],
  ["REMOVE_CANCELLED", "Đã giữ lại dữ liệu cũ"],
  ["REMOVE_FAILED", "Chưa xoá được dữ liệu cũ. Hãy đóng bản cũ nếu còn mở, rồi thử lại"],
  ["NOT_UTF8", "Tệp SRT không phải UTF-8. Hãy lưu lại bằng Notepad với mã hoá UTF-8"],
  ["BAD_PICTURE", "Ảnh này không dùng được. Hãy thử ảnh khác"],
  ["UNKNOWN_FORMAT", "Chỉ lưu được WAV, MP3 hoặc M4A"],
  ["ENGINE_CRASHED", "Bộ đọc gặp lỗi bất ngờ. Hãy bấm chạy tiếp để thử lại"],
  ["too short", "Đoạn mẫu quá ngắn. Hãy chọn đoạn có ít nhất 3 giây tiếng nói"],
  ["longer than ten minutes", "Tệp mẫu dài hơn 10 phút. Hãy cắt ngắn trước"],
  ["has no audio", "Tệp không có âm thanh"],
];

export function errorText(error: unknown): string {
  const raw = error instanceof Error ? error.message : String(error);
  const pro = reasonIn(raw);
  if (pro) return reasonText(pro);
  const known = MESSAGES.find(([code]) => raw.includes(code));
  return known ? known[1] : raw;
}

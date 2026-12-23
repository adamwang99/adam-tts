// Install silently, open the window, download the voices, read a sentence,
// start the program twice, uninstall. Run on a throwaway machine only.
import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, renameSync, statSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const check = (what, ok, detail = "") => {
  console.log(ok ? "PASS" : "FAIL", what, detail);
  if (!ok) process.exitCode = 1;
};
const until = async (what, seconds, probe) => {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(1000)) {
    const value = await probe();
    if (value) return value;
  }
  throw new Error(`${what}: not within ${seconds} s`);
};

mkdirSync("proof", { recursive: true });
const setup = resolve("installer", readdirSync("installer").find((f) => f.endsWith("-setup.exe")));
const home = join(process.env.LOCALAPPDATA, "Adam TTS"), exe = join(home, "adam-tts.exe");
execFileSync(setup, ["/S"]);
await until("install", 120, () => existsSync(exe));
check("installed", true, readdirSync(home).join(", "));
check("licences installed", existsSync(join(home, "LICENSE.md")) && existsSync(join(home, "licenses/third-party.txt")));

/** Libraries the program names that are neither beside it nor part of this Windows. */
const missing = () => [...new Set(readFileSync(exe).toString("latin1").match(/\b[\w-]+\.dll(?=\0)/gi))]
  .filter((dll) => !/^api-ms|^ext-ms/i.test(dll) && ![home, "C:/Windows/System32"].some((folder) => existsSync(join(folder, dll))));
// This machine runs everything elevated, where WebView2 listens to policies only.
execFileSync("reg", ["add", "HKLM\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments", "/v", "adam-tts.exe", "/d", "--remote-debugging-port=9333", "/f"]);
// A fresh Windows has no C++ runtime; the program must bring its own.
for (const dll of ["msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll"]) {
  const file = `C:\\Windows\\System32\\${dll}`;
  if (!existsSync(file)) continue;
  execFileSync("takeown", ["/F", file, "/A"]);
  execFileSync("icacls", [file, "/grant", "Administrators:F"]);
  renameSync(file, `${file}.away`);
}
const start = () => spawn(exe, { stdio: "ignore" })
  .on("exit", (code) => code && console.log(`program ended with 0x${code.toString(16)}; not on this Windows:`, missing().join(", ")));
const running = () => execFileSync("tasklist", ["/FI", "IMAGENAME eq adam-tts.exe", "/NH"]).toString().split("adam-tts.exe").length - 1;
start();
/** The whole screen, for what the page itself cannot show: error boxes of Windows. */
const screen = () => execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $size = [Windows.Forms.SystemInformation]::VirtualScreen
  $picture = New-Object Drawing.Bitmap $size.Width, $size.Height
  [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $size.Size)
  $picture.Save("$pwd/proof/screen.png")
  Get-Process | Where-Object { $_.MainWindowTitle -or $_.Name -match "adam-tts|webview" } | Format-Table Id, Name, MainWindowTitle | Out-String`]).toString();
process.on("uncaughtException", (error) => {
  console.log("FAIL", error.message, "\nnot on this Windows:", missing().join(", "), screen());
  process.exit(1);
});
const target = await until("window", 90, async () => {
  try { return (await (await fetch("http://127.0.0.1:9333/json")).json()).find((t) => t.type === "page"); } catch { return null; }
});
const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((done) => (socket.onopen = done));
let id = 0;
const send = (method, params = {}) => new Promise((done) => {
  const mine = ++id;
  const hear = (e) => {
    const m = JSON.parse(e.data);
    if (m.id === mine) { socket.removeEventListener("message", hear); done(m.result); }
  };
  socket.addEventListener("message", hear);
  socket.send(JSON.stringify({ id: mine, method, params }));
});
const run = async (code) => {
  const { result, exceptionDetails } = await send("Runtime.evaluate", { expression: `(async () => ${code})()`, awaitPromise: true, returnByValue: true });
  if (exceptionDetails) throw new Error(JSON.stringify(exceptionDetails.exception?.value ?? exceptionDetails.text));
  return result.value;
};
const call = (name, args = {}) => run(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(name)}, ${JSON.stringify(args)})`);
const picture = async (name) => writeFileSync(`proof/${name}.png`, Buffer.from((await send("Page.captureScreenshot")).data, "base64"));

await until("menu", 60, () => run(`document.querySelectorAll("nav > button").length`));
check("menu", true, await run(`[...document.querySelectorAll("nav > button")].map((b) => b.innerText).join(" | ")`));
await picture("1-first-start");

await call("install", { vietnamese: true, english: true });
let boot = await until("voice download", 1200, async () => {
  const now = await call("boot");
  return now.vietnamese.installed && now.english.installed && now;
});
check("voices downloaded", true, `${((boot.vietnamese.bytes + boot.english.bytes) / 1e6).toFixed(0)} MB`);
check("no trial voices", boot.voices.length > 200 && boot.voices.every((v) => v.kind === "english" || v.kind === "donated"), `${boot.voices.length} voices`);

const voice = boot.voices[0].id;
const [task] = await call("create_task", { request: { title: "hello", kind: "text", tuning: boot.settings.tuning, englishVoice: null, format: "mp3", subtitles: false,
  blocks: [{ text: "Xin chào, câu này được đọc trên một máy mới. Good morning, and welcome.", voice, speed: 1, pauseMs: 300 }] } });
const read = await until("reading", 300, async () => (await call("boot")).tasks.find((t) => t.id === task && ["done", "failed"].includes(t.status)));
check("read aloud", read.status === "done" && existsSync(read.output) && statSync(read.output).size > 5000, `${read.seconds} s ${read.error ?? ""}`);
if (read.output) copyFileSync(read.output, "proof/hello.mp3");
await picture("2-after-reading");

start();
await sleep(5000);
check("second start opens no second program", running() === 1, `${running()} running`);

execFileSync("taskkill", ["/IM", "adam-tts.exe", "/F"]);
await sleep(2000);
execFileSync(join(home, "uninstall.exe"), ["/S"]);
await until("uninstall", 60, () => !existsSync(exe));
check("uninstalled", true);
process.exit();

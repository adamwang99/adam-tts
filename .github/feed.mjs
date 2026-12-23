// Name the signed installer and write latest.json, which installed copies read
// to find a new version. Attach every file in `out` to the release v<version>.
import { copyFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";

const { version } = JSON.parse(readFileSync("app/src-tauri/tauri.conf.json", "utf8"));
const folder = "target/release/bundle/nsis";
const built = readdirSync(folder).filter((f) => f.endsWith(`_${version}_x64-setup.exe`));
if (built.length !== 1) throw new Error(`expected one installer of ${version}, found ${built.length}`);
const name = `Adam-TTS-${version}-x64-setup.exe`;

mkdirSync("out", { recursive: true });
copyFileSync(`${folder}/${built[0]}`, `out/${name}`);
writeFileSync("out/latest.json", JSON.stringify({
  version,
  notes: `https://github.com/adamwang99/adam-tts/releases/tag/v${version}`,
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": {
      signature: readFileSync(`${folder}/${built[0]}.sig`, "utf8").trim(),
      url: `https://github.com/adamwang99/adam-tts/releases/download/v${version}/${name}`,
    },
  },
}, null, 2));

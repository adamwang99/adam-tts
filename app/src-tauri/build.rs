use std::path::PathBuf;
use std::process::Command;
use std::{env, fs};

/// ONNX Runtime needs the Microsoft C++ runtime, which a fresh Windows does not
/// have. The installer puts it beside the program.
const RUNTIME: [&str; 4] = ["msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll"];

/// The newest redistributable runtime of the installed Visual Studio.
fn runtime_folder() -> Option<PathBuf> {
    let vswhere = PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Microsoft Visual Studio/Installer/vswhere.exe");
    let found = Command::new(vswhere).args(["-products", "*", "-utf8", "-property", "installationPath"]).output().ok()?;
    let inside = |folder: PathBuf| fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    let installed = String::from_utf8(found.stdout).ok()?;
    installed
        .lines()
        .flat_map(|root| inside(PathBuf::from(root).join("VC/Redist/MSVC")))
        .flat_map(|version| inside(version.join("x64")))
        .filter(|folder| RUNTIME.iter().all(|dll| folder.join(dll).exists()))
        .max()
}

fn main() {
    let folder = runtime_folder().expect("the Visual C++ redistributable files come with the Microsoft C++ build tools");
    fs::create_dir_all("runtime").expect("a writable source folder");
    for dll in RUNTIME {
        let (from, to) = (folder.join(dll), PathBuf::from("runtime").join(dll));
        // Writing only what changed keeps the next build from starting over.
        if fs::read(&from).ok() != fs::read(&to).ok() {
            fs::copy(&from, &to).expect("a copy of the C++ runtime");
        }
    }
    tauri_build::build();
}

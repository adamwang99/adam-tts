//! Maps the `hf://owner/repo/file@revision` paths of the model configs onto a
//! local folder. Unlike upstream, nothing is fetched here.

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use anyhow::{Result, bail};

static ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);

pub fn set_root(root: &Path) {
    *ROOT.write().expect("root lock") = Some(root.to_path_buf());
}

pub fn download_if_necessary(file_path: &str) -> Result<PathBuf> {
    let Some(rest) = file_path.strip_prefix("hf://") else {
        return Ok(PathBuf::from(file_path));
    };
    let relative = rest.split('@').next().unwrap_or(rest);
    let root = ROOT.read().expect("root lock");
    let Some(root) = root.as_ref() else { bail!("the model folder is not set") };
    let path = root.join(relative);
    if !path.is_file() {
        bail!("missing model file {}", path.display());
    }
    Ok(path)
}

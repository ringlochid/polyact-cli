//! Each payload directory keeps its own random staging namespace. Reserve it
//! durably before writing any data. Never claim tempfile's generic names: an
//! old .tmp file and a user's file cannot be distinguished after a crash.

use super::create_file;
use super::invalid;
use super::open_file;
use super::sync_directory;
use std::io;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use tempfile::NamedTempFile;
use uuid::Uuid;

const MARKER: &str = ".polyact-staging";
const PREFIX: &str = ".polyact-pending-";
const SALT: usize = 16;

fn owner(dir: &Path) -> io::Result<String> {
    let outputs = dir.ends_with("outputs");
    let process = if outputs {
        dir.parent().unwrap_or(dir)
    } else {
        dir
    };
    let id = process
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| invalid("invalid process directory name"))?;
    Ok(format!(
        "polyact-stage-v1/{id}/{}",
        if outputs { "outputs" } else { "journal" }
    ))
}

// An incomplete bootstrap file must never sit inside the directory whose
// contents depend on it for ownership checks. Keep the scratch file next to
// the process directories on the same filesystem, outside each deletion set.
fn publish_owner(dir: &Path, contents: &str) -> io::Result<()> {
    let process = if dir.ends_with("outputs") {
        dir.parent()
            .ok_or_else(|| invalid("missing process directory"))?
    } else {
        dir
    };
    let parent = process
        .parent()
        .ok_or_else(|| invalid("missing process root"))?;
    let mut file = tempfile::Builder::new()
        .prefix(".polyact-owner-")
        .rand_bytes(SALT)
        .make_in(parent, create_file)?;
    file.write_all(contents.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist_noclobber(dir.join(MARKER))
        .map_err(|err| err.error)?;
    sync_directory(dir)?;
    sync_directory(parent)
}

fn namespace(dir: &Path, create: bool) -> io::Result<String> {
    let marker = dir.join(MARKER);
    let owner = owner(dir)?;
    let prefix = format!("{owner}/");
    let mut contents = String::new();
    match open_file(&marker, false, false) {
        Ok(file) => {
            file.take(1024).read_to_string(&mut contents)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound && create => {
            contents = format!("{prefix}{}", Uuid::new_v4().simple());
            publish_owner(dir, &contents)?;
        }
        Err(e) => return Err(e),
    }
    let token = contents
        .strip_prefix(&prefix)
        .filter(|token| token.len() == 32 && token.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| invalid("unrecognized staging owner"))?;
    Ok(format!("{PREFIX}{token}-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_owner_is_published_complete_and_never_replaces_unknown_data() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("id");
        let outputs = dir.join("outputs");
        std::fs::create_dir_all(&outputs).unwrap();
        for root in [&dir, &outputs] {
            let marker = root.join(MARKER);
            std::fs::write(&marker, "unknown").unwrap();
            assert!(publish_owner(root, "replacement").is_err());
            assert!(temporary(root).is_err());
            assert_eq!(std::fs::read_to_string(&marker).unwrap(), "unknown");
            std::fs::remove_file(&marker).unwrap();
            let temp = temporary(root).unwrap();
            assert!(owned(root, MARKER).unwrap());
            assert!(owned(root, temp.path().file_name().unwrap().to_str().unwrap()).unwrap());
        }
    }
}

pub(in crate::polyact) fn temporary(dir: &Path) -> io::Result<NamedTempFile> {
    let prefix = namespace(dir, true)?;
    tempfile::Builder::new()
        .prefix(&prefix)
        .rand_bytes(SALT)
        .make_in(dir, create_file)
}

/// Called under the process lock, in addition to the journal header check.
pub(in crate::polyact) fn owned(dir: &Path, name: &str) -> io::Result<bool> {
    if name != MARKER && !name.starts_with(PREFIX) {
        return Ok(false);
    }
    let prefix = namespace(dir, false)?;
    Ok(name == MARKER
        || name.strip_prefix(&prefix).is_some_and(|suffix| {
            suffix.len() == SALT && suffix.bytes().all(|c| c.is_ascii_alphanumeric())
        }))
}

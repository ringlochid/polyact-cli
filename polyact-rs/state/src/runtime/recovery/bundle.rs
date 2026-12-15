//! A database and its sidecars move together. Prepare hard links to the full
//! set before retiring any original name. A second link to the manifest is
//! the durable, exclusive recovery marker. No marker supplies a source path.

use super::BACKUP_DIR_NAME;
use super::RuntimeDbBackup;
use super::file_name;
use super::sqlite_paths;
use serde::Deserialize;
use serde::Serialize;
use std::fs;
use std::fs::File;
use std::io;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;

const MANIFEST: &str = ".polyact-backup-v1";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    version: u8,
    database: String,
    directory: String,
    present: [bool; 4],
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "unrecognized or changed SQLite recovery files",
    )
}

fn marker(db: &Path) -> PathBuf {
    let mut path = db.as_os_str().to_owned();
    path.push(".polyact-recovery-v1");
    PathBuf::from(path)
}

fn home(db: &Path) -> &Path {
    db.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    let metadata = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(invalid());
        }
    }
    if metadata.is_symlink() {
        return Err(invalid());
    }
    Ok(Some(metadata))
}

fn regular(path: &Path) -> io::Result<bool> {
    match metadata(path)? {
        Some(m) if m.is_file() => Ok(true),
        None => Ok(false),
        _ => Err(invalid()),
    }
}

fn require_directory(path: &Path) -> io::Result<()> {
    if !metadata(path)?.is_some_and(|m| m.is_dir()) {
        return Err(invalid());
    }
    Ok(())
}

fn sync_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn same_file(a: &Path, b: &Path) -> io::Result<()> {
    if !regular(a)? || !regular(b)? || file_id::get_file_id(a)? != file_id::get_file_id(b)? {
        return Err(invalid());
    }
    Ok(())
}

pub(super) fn backup(db: &Path) -> io::Result<Vec<RuntimeDbBackup>> {
    if let Some(backups) = resume(db)? {
        return Ok(backups);
    }
    let (plan, guard) = prepare(db)?;
    finish(db, plan, guard)
}

fn prepare(db: &Path) -> io::Result<(Plan, File)> {
    let root = home(db).join(BACKUP_DIR_NAME);
    fs::create_dir_all(&root)?;
    require_directory(&root)?;
    let directory = tempfile::Builder::new()
        .prefix("sqlite-")
        .rand_bytes(12)
        .tempdir_in(&root)?;
    let mut plan = Plan {
        version: 1,
        database: file_name(db)?.to_str().ok_or_else(invalid)?.to_owned(),
        directory: file_name(directory.path())?
            .to_str()
            .ok_or_else(invalid)?
            .to_owned(),
        present: [false; 4],
    };
    for (index, source) in sqlite_paths(db).into_iter().enumerate() {
        if regular(&source)? {
            // No overwrite, including on filesystems without hard-link support.
            let destination = directory.path().join(file_name(&source)?);
            fs::hard_link(&source, &destination)?;
            same_file(&source, &destination)?;
            plan.present[index] = true;
        }
    }
    if !plan.present.contains(&true) {
        return Err(io::Error::other(
            "no PolyAct runtime database files were found to back up",
        ));
    }
    let receipt = directory.path().join(MANIFEST);
    let guard = File::create_new(&receipt)?;
    guard.try_lock()?;
    serde_json::to_writer(&guard, &plan)?;
    guard.sync_all()?;
    sync_dir(directory.path())?;
    sync_dir(&root)?;
    fs::hard_link(&receipt, marker(db))?;
    // From this point even a failed operation must retain all backup links.
    let _ = directory.keep();
    sync_dir(home(db))?;
    Ok((plan, guard))
}

pub(super) fn resume(db: &Path) -> io::Result<Option<Vec<RuntimeDbBackup>>> {
    let pending = marker(db);
    if !regular(&pending)? {
        return Ok(None);
    }
    let guard = File::options().read(true).write(true).open(pending)?;
    guard.try_lock()?;
    if guard.metadata()?.len() > 4096 {
        return Err(invalid());
    }
    let plan: Plan = serde_json::from_reader((&guard).take(4096))?;
    finish(db, plan, guard).map(Some)
}

fn finish(db: &Path, plan: Plan, _guard: File) -> io::Result<Vec<RuntimeDbBackup>> {
    if plan.version != 1
        || file_name(db)?.to_str() != Some(plan.database.as_str())
        || !plan.present.contains(&true)
        || !plan
            .directory
            .strip_prefix("sqlite-")
            .is_some_and(|name| name.len() == 12 && name.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err(invalid());
    }
    let root = home(db).join(BACKUP_DIR_NAME);
    let dir = root.join(&plan.directory);
    require_directory(&root)?;
    require_directory(&dir)?;
    same_file(&marker(db), &dir.join(MANIFEST))?;
    let mut backups = Vec::new();
    // Validate the entire bundle before retiring even one name. A file
    // recreated by another owner is never considered a leftover sidecar.
    for (index, original_path) in sqlite_paths(db).into_iter().enumerate() {
        let backup_path = dir.join(file_name(&original_path)?);
        if regular(&backup_path)? != plan.present[index] {
            return Err(invalid());
        }
        if !plan.present[index] {
            if regular(&original_path)? {
                return Err(invalid());
            }
            continue;
        }
        if regular(&original_path)? {
            same_file(&original_path, &backup_path)?;
        }
        backups.push(RuntimeDbBackup {
            original_path,
            backup_path,
        });
    }
    // Retire sidecars before the main name. Every retained file already has
    // its verified backup link. An interruption here is safe to resume.
    for backup in backups.iter().rev() {
        if regular(&backup.original_path)? {
            same_file(&backup.original_path, &backup.backup_path)?;
            fs::remove_file(&backup.original_path)?;
        }
    }
    sync_dir(home(db))?;
    same_file(&marker(db), &dir.join(MANIFEST))?;
    fs::remove_file(marker(db))?;
    sync_dir(home(db))?;
    Ok(backups)
}

#[cfg(test)]
mod tests;

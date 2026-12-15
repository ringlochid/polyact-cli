//! Archive and unarchive move only the native owner, which is the sole list
//! entry. Keep its journal path stable so links to saved tool outputs survive.
//! Cleanup is per validated process ID, never a recursive walk of the home.

use super::super::journal;
use super::super::journal::Journal;
use super::super::store::Entry;
use polyact_protocol::ThreadId;
use serde::Deserialize;
use std::fs;
use std::io;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;

const LOCK: &str = "journal.lock";
const PLAIN: &str = "journal.jsonl";
const ARCHIVE: &str = "journal.jsonl.zst";

fn process_dir(home: &Path, id: ThreadId) -> PathBuf {
    home.join("processes").join(id.to_string())
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn has_owner(dir: &Path) -> io::Result<bool> {
    if let Err(error) = fs::symlink_metadata(dir) {
        return if error.kind() == io::ErrorKind::NotFound {
            Ok(false)
        } else {
            Err(error)
        };
    }
    match journal::prepare_directory(dir, false) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
        result => result?,
    }
    journal::open_file(&dir.join(LOCK), false, false)?;
    Ok(true)
}

/// A same-named directory is insufficient proof that these are our files.
fn verify_header(reader: impl Read, id: ThreadId) -> io::Result<()> {
    #[derive(Deserialize)]
    struct Header {
        version: u32,
        record: Entry,
    }
    let mut line = Vec::new();
    BufReader::new(reader.take(1024 * 1024)).read_until(b'\n', &mut line)?;
    if !line.ends_with(b"\n") {
        return Err(invalid("invalid process journal header"));
    }
    let header: Header = serde_json::from_slice(&line).map_err(io::Error::other)?;
    match header {
        Header {
            version: 1,
            record: Entry::Create(metadata),
        } if metadata.id == id.to_string() => Ok(()),
        _ => Err(invalid(
            "process journal does not belong to this conversation",
        )),
    }
}

pub(super) fn compress(home: &Path, id: ThreadId) -> io::Result<bool> {
    let dir = process_dir(home, id);
    if !has_owner(&dir)? {
        return Ok(false);
    }
    let file = match journal::open_file(&dir.join(PLAIN), false, false) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
        result => result?,
    };
    verify_header(file, id)?;
    // The journal rechecks age under its exclusive lock, skips a live writer,
    // verifies the compressed bytes, and publishes before removing the plain file.
    Journal::<Entry>::compress_if_idle(&dir)
}

/// Only consider IDs already authorized and filtered by the native list.
pub fn compress_listed(home: &Path, ids: Vec<ThreadId>) {
    if ids.is_empty() {
        return;
    }
    let home = home.to_path_buf();
    tokio::task::spawn_blocking(move || {
        for id in ids {
            if let Err(err) = compress(&home, id) {
                tracing::debug!(%id, %err,"skipping process compression");
            }
        }
    });
}

/// Hold the process writer lock across native deletion. Dropping this guard
/// after any native failure leaves every process file in place.
pub struct DeleteProcess {
    dir: PathBuf,
    id: ThreadId,
    lock: journal::WriterLock,
}

impl DeleteProcess {
    pub async fn prepare(home: &Path, id: ThreadId) -> io::Result<Option<Self>> {
        let home = home.to_path_buf();
        tokio::task::spawn_blocking(move || Self::checked(&home, id))
            .await
            .map_err(io::Error::other)?
    }

    fn checked(home: &Path, id: ThreadId) -> io::Result<Option<Self>> {
        let dir = process_dir(home, id);
        if !has_owner(&dir)? {
            return Ok(None);
        }
        let lock = journal::acquire(&dir)?;
        let guard = Self { dir, id, lock };
        guard.files()?;
        Ok(Some(guard))
    }

    fn files(&self) -> io::Result<Vec<PathBuf>> {
        journal::prepare_directory(&self.dir, false)?;
        let mut journal_found = false;
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let path = entry.path();
            match entry.file_name().to_str() {
                Some(LOCK) => {
                    journal::open_file(&path, false, false)?;
                }
                Some(journal::COMMITTED) => {
                    journal::committed_length(&self.dir)?;
                    files.push(path);
                }
                Some(PLAIN) => {
                    verify_header(journal::open_file(&path, false, false)?, self.id)?;
                    journal_found = true;
                    files.push(path);
                }
                Some(ARCHIVE) => {
                    let file = journal::open_file(&path, false, false)?;
                    verify_header(zstd::stream::read::Decoder::new(file)?, self.id)?;
                    journal_found = true;
                    files.push(path);
                }
                Some("outputs") => {
                    journal::prepare_directory(&path, false)?;
                    for output in fs::read_dir(&path)? {
                        let output = output?;
                        let name = output.file_name();
                        let name = name
                            .to_str()
                            .ok_or_else(|| invalid("invalid output name"))?;
                        if !name.strip_suffix(".txt").is_some_and(|s| {
                            s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
                        }) && !journal::staging::owned(&path, name)?
                        {
                            return Err(invalid("unrecognized file in process outputs"));
                        }
                        journal::open_file(&output.path(), false, false)?;
                        files.push(output.path());
                    }
                }
                Some(name) if journal::staging::owned(&self.dir, name)? => {
                    journal::open_file(&path, false, false)?;
                    files.push(path);
                }
                _ => return Err(invalid("unrecognized file in process directory")),
            }
        }
        if !journal_found {
            return Err(invalid("process journal is missing"));
        }
        Ok(files)
    }

    pub async fn finish(self) -> io::Result<()> {
        tokio::task::spawn_blocking(move || self.remove_owned())
            .await
            .map_err(io::Error::other)?
    }

    fn remove_owned(self) -> io::Result<()> {
        // Repeat the preflight after the native transaction. Never follow paths
        // embedded in the journal (especially workspaces or source checkouts).
        let files = self.files()?;
        let outputs = self.dir.join("outputs");
        for file in files
            .iter()
            .filter(|file| file.parent() == Some(outputs.as_path()))
        {
            fs::remove_file(file)?;
        }
        if outputs.try_exists()? {
            fs::remove_dir(&outputs)?;
        }
        for file in files
            .iter()
            .filter(|file| file.parent() == Some(self.dir.as_path()))
        {
            fs::remove_file(file)?;
        }
        fs::remove_file(self.dir.join(LOCK))?;
        drop(self.lock);
        fs::remove_dir(&self.dir)?;
        if let Some(parent) = self.dir.parent() {
            journal::sync_directory(parent)?;
        }
        Ok(())
    }
}

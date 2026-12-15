//! A running session keeps its original history ID when another writer
//! installs a trimmed tail. Separate a logical log from its file revision.
//! Only this writer's replacements are mapped; unrelated files use their own ID.

use super::check_file;
use super::ensure_owner_only_permissions;
use super::log_identity;
use serde::Deserialize;
use serde::Serialize;
use std::fs::File;
use std::fs::Metadata;
use std::io;
use std::io::Read;
use std::path::Path;
use std::time::Duration;
use std::time::UNIX_EPOCH;

const ID_FILE: &str = "history.jsonl.identity";

#[derive(Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Stamp {
    file_id: u64,
    // Distinguish recycled inodes where the filesystem exposes a birth time.
    created: Option<Duration>,
}

impl Stamp {
    fn for_file(metadata: &Metadata) -> Option<Self> {
        Some(Self {
            file_id: log_identity(metadata)?,
            created: metadata
                .created()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok()),
        })
    }
}

// Publish both possible file versions before the rename. After an error or
// crash, the ID is valid for whichever complete copy is actually installed.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    version: u8,
    log_id: u64,
    original: Stamp,
    replacement: Stamp,
}

fn read(path: &Path) -> io::Result<Option<Identity>> {
    let marker = path.with_file_name(ID_FILE);
    check_file(&marker)?;
    let file = match File::open(marker) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if file.metadata()?.len() > 1024 {
        return Err(io::Error::other("oversized history identity"));
    }
    let identity: Identity = serde_json::from_reader(file.take(1024))?;
    if identity.version != 1 {
        return Err(io::Error::other("unsupported history identity"));
    }
    Ok(Some(identity))
}

fn resolve(stamp: &Stamp, identity: Option<Identity>) -> u64 {
    identity
        .filter(|id| *stamp == id.original || *stamp == id.replacement)
        .map_or(stamp.file_id, |id| id.log_id)
}

pub(super) fn logical_id(path: &Path, metadata: &Metadata) -> Option<u64> {
    let stamp = Stamp::for_file(metadata)?;
    Some(resolve(&stamp, read(path).unwrap_or_default()))
}

pub(super) fn prepare_trim(path: &Path, old: &Metadata, new: &Metadata) -> io::Result<()> {
    let (Some(original), Some(replacement)) = (Stamp::for_file(old), Stamp::for_file(new)) else {
        return Ok(());
    };
    let identity = Identity {
        version: 1,
        log_id: resolve(&original, read(path)?),
        original,
        replacement,
    };
    let parent = path.parent().unwrap_or(Path::new("."));
    let mut marker = tempfile::Builder::new()
        .prefix(".history-id-")
        .tempfile_in(parent)?;
    ensure_owner_only_permissions(marker.as_file())?;
    serde_json::to_writer(marker.as_file_mut(), &identity)?;
    marker.as_file().sync_all()?;
    marker
        .persist(path.with_file_name(ID_FILE))
        .map_err(|err| err.error)?;
    #[cfg(unix)]
    File::open(parent)?.sync_all()?;
    Ok(())
}

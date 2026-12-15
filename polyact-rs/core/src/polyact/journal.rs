//! One process, one writer, one newline-terminated JSON transaction per append.
//! The caller records the consumed event IDs and effects together in T. An I/O
//! error can leave an entire transaction on disk. Drop the writer, replay, then
//! decide what remains to do. Never retry an uncertain append on this handle.

use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::io::BufRead;
use std::io::BufReader;
use std::io::ErrorKind;
use std::io::Read;
use std::io::Seek;
use std::io::Write;
use std::marker::PhantomData;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tempfile::NamedTempFile;
pub(super) mod staging;
use staging::temporary;

const VERSION: u32 = 1;
const LOCK: &str = "journal.lock";
const PLAIN: &str = "journal.jsonl";
pub(super) const COMMITTED: &str = "journal.committed";
const ARCHIVE: &str = "journal.jsonl.zst";
const COLD_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Row<T> {
    version: u32,
    record: T,
}

pub(super) struct Journal<T> {
    // Taking the file before a write poisons the handle on any write/sync error.
    file: Option<File>,
    committed: File,
    record: PhantomData<fn() -> T>,
    // Do not unlink the lock file. Another writer could lock a different inode.
    _lock: WriterLock,
}

impl<T: Serialize + DeserializeOwned> Journal<T> {
    /// Never open a writer or restore an archive for a historical read.
    pub(super) fn snapshot(dir: &Path) -> io::Result<Vec<T>> {
        prepare_directory(dir, false)?;
        open_file(&dir.join(LOCK), false, false)?;
        let mut records = Vec::new();
        let mut collect = |row| records.push(row);
        match (
            existing(&dir.join(PLAIN), false)?,
            existing(&dir.join(ARCHIVE), false)?,
        ) {
            (Some(mut file), archive) => {
                if let Some(compressed) = archive {
                    verify(&mut file, compressed)?;
                    file.rewind()?;
                }
                // Sample the length before checking for a publisher. Old
                // journals have no marker and can end in a torn append.
                let len = file.metadata()?.len();
                let published = committed_length(dir)?;
                let limit = published.unwrap_or(len);
                if limit > file.metadata()?.len() {
                    return Err(invalid("published journal length exceeds file size"));
                }
                let (bytes, partial) = scan(file.take(limit), &mut collect)?;
                if published.is_some() && (partial || bytes != limit) {
                    return Err(invalid("incomplete published journal"));
                }
            }
            (None, Some(file)) => {
                let decoder = zstd::stream::read::Decoder::new(file)?;
                let (bytes, partial) = scan(decoder, &mut collect)?;
                if partial || bytes == 0 {
                    return Err(invalid("incomplete journal archive"));
                }
            }
            (None, None) => {
                return Err(io::Error::new(
                    ErrorKind::NotFound,
                    "process journal missing",
                ));
            }
        }
        Ok(records)
    }

    pub(super) fn open(dir: &Path) -> io::Result<(Self, Vec<T>)> {
        Self::open_inner(dir, true)
    }

    pub(super) fn open_existing(dir: &Path) -> io::Result<(Self, Vec<T>)> {
        Self::open_inner(dir, false)
    }

    fn open_inner(dir: &Path, create: bool) -> io::Result<(Self, Vec<T>)> {
        prepare_directory(dir, create)?;
        let lock = acquire_inner(dir, create)?;
        let plain = dir.join(PLAIN);
        let archive = dir.join(ARCHIVE);
        let mut records = Vec::new();
        let mut collect = |record| records.push(record);
        let file = match (existing(&plain, true)?, existing(&archive, false)?) {
            (None, None) if !create => {
                return Err(io::Error::new(
                    ErrorKind::NotFound,
                    "process journal missing",
                ));
            }
            (None, None) => {
                let file = create_file(&plain)?;
                file.sync_all()?;
                sync_directory(dir)?;
                file
            }
            (Some(mut file), None) => {
                replay(
                    &mut file,
                    if create {
                        Tail::Repair
                    } else {
                        Tail::AfterHeader
                    },
                    &mut collect,
                )?;
                // A previous process may have died after writing a complete line
                // but before syncing it. Make replay durable before publishing it.
                file.sync_all()?;
                file
            }
            (None, Some(compressed)) => {
                let mut output = temporary(dir)?;
                let mut decoder = zstd::stream::read::Decoder::new(compressed)?;
                if io::copy(&mut decoder, output.as_file_mut())? == 0 {
                    return Err(invalid("empty journal archive"));
                }
                drop(decoder);
                replay(output.as_file_mut(), Tail::Strict, &mut collect)?;
                publish(dir, output, &plain, &archive)?
            }
            (Some(mut file), Some(compressed)) => {
                // A crash between publication and unlink can leave both names.
                // Never guess which copy wins if they differ.
                verify(&mut file, compressed)?;
                replay(&mut file, Tail::Strict, &mut collect)?;
                file.sync_all()?;
                sync_directory(dir)?;
                fs::remove_file(archive)?;
                sync_directory(dir)?;
                file
            }
        };
        // This is a publication hint, never an input to recovery. The journal
        // itself is synced first. Reopen always rebuilds the hint from replay.
        let len = file.metadata()?.len();
        let committed = match existing(&dir.join(COMMITTED), true)? {
            Some(mut marker) => {
                check_marker(&mut marker)?;
                publish_length(&mut marker, len)?;
                marker
            }
            None => {
                let mut marker = temporary(dir)?;
                marker.write_all(MAGIC)?;
                publish_length(marker.as_file_mut(), len)?;
                marker.as_file().sync_all()?;
                marker
                    .persist_noclobber(dir.join(COMMITTED))
                    .map_err(|e| e.error)?
            }
        };
        let journal = Self {
            committed,
            file: Some(file),
            record: PhantomData,
            _lock: lock,
        };
        Ok((journal, records))
    }

    pub(super) fn append(&mut self, record: &T) -> io::Result<()> {
        self.append_with_sync(record, File::sync_all)
    }

    fn append_with_sync(
        &mut self,
        record: &T,
        sync: impl FnOnce(&File) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut bytes = serde_json::to_vec(&Row {
            version: VERSION,
            record,
        })
        .map_err(invalid)?;
        // A custom Serialize implementation may contain verbatim raw JSON.
        if bytes.contains(&b'\n') {
            return Err(invalid("a transaction must occupy one line"));
        }
        bytes.push(b'\n');
        let mut file = self.file.take().ok_or_else(|| {
            io::Error::other("previous append failed; reopen and replay the process journal")
        })?;
        file.write_all(&bytes)?;
        sync(&file)?;
        publish_length(&mut self.committed, file.stream_position()?)?;
        self.file = Some(file);
        Ok(())
    }

    /// Called by maintenance, never by a live writer. Compression changes storage
    /// only. A busy process or a previous interrupted publication waits for open.
    pub(super) fn compress_if_idle(dir: &Path) -> io::Result<bool> {
        prepare_directory(dir, false)?;
        let plain = dir.join(PLAIN);
        if !plain.try_exists()? {
            return Ok(false);
        }
        let _lock = match acquire(dir) {
            Err(err) if err.kind() == ErrorKind::WouldBlock => return Ok(false),
            result => result?,
        };
        let archive = dir.join(ARCHIVE);
        let Some(mut input) = existing(&plain, false)? else {
            return Ok(false);
        };
        let metadata = input.metadata()?;
        if metadata.len() == 0
            || metadata.modified()?.elapsed().unwrap_or_default() < COLD_AGE
            || existing(&archive, false)?.is_some()
        {
            return Ok(false);
        }
        // Only foreground recovery may trim a partially written last line.
        replay(&mut input, Tail::Strict, |_: T| {})?;
        input.rewind()?;
        let mut output = temporary(dir)?;
        let mut encoder = zstd::stream::write::Encoder::new(output.as_file_mut(), 3)?;
        encoder.include_checksum(true)?;
        encoder.set_pledged_src_size(Some(metadata.len()))?;
        io::copy(&mut input, &mut encoder)?;
        encoder.finish()?;
        output.as_file_mut().rewind()?;
        verify(&mut input, output.as_file())?;
        drop(input);
        publish(dir, output, &archive, &plain)?;
        Ok(true)
    }
}

const MAGIC: &[u8; 8] = b"PA-LEN01";

fn check_marker(file: &mut File) -> io::Result<()> {
    let mut magic = [0; 8];
    file.read_exact(&mut magic)?;
    if &magic != MAGIC || file.metadata()?.len() != 24 {
        return Err(invalid("invalid journal length marker"));
    }
    Ok(())
}

// Keep a guard word alongside the length so a reader overlapping an
// in-place update can detect torn bytes. No second sync on the hot path.
fn publish_length(file: &mut File, bytes: u64) -> io::Result<()> {
    file.seek(io::SeekFrom::Start(MAGIC.len() as u64))?;
    let mut marker = [0; 16];
    marker[..8].copy_from_slice(&bytes.to_le_bytes());
    marker[8..].copy_from_slice(&(!bytes).to_le_bytes());
    file.write_all(&marker)
}

pub(super) fn committed_length(dir: &Path) -> io::Result<Option<u64>> {
    let Some(mut file) = existing(&dir.join(COMMITTED), false)? else {
        return Ok(None);
    };
    check_marker(&mut file)?;
    let mut bytes = [0; 8];
    let mut guard = [0; 8];
    file.read_exact(&mut bytes)?;
    file.read_exact(&mut guard)?;
    let bytes = u64::from_le_bytes(bytes);
    if bytes != !u64::from_le_bytes(guard) {
        return Err(invalid("journal length changed, retry the read"));
    }
    Ok(Some(bytes))
}

fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message.to_string())
}

enum Tail {
    Strict,
    Repair,
    // Only the creator knows the actual cwd and creation time. A cold reader
    // must leave an interrupted first record alone until a real reopen.
    AfterHeader,
}

// After successful replay the cursor is at the end of the last committed row.
fn replay<T: DeserializeOwned>(
    file: &mut File,
    tail: Tail,
    accept: impl FnMut(T),
) -> io::Result<()> {
    file.rewind()?;
    let (committed, partial) = scan(&mut *file, accept)?;
    if partial {
        if matches!(tail, Tail::Strict) || (committed == 0 && matches!(tail, Tail::AfterHeader)) {
            return Err(invalid(format!(
                "incomplete journal row at byte {committed}"
            )));
        }
        file.set_len(committed)?;
        file.seek(io::SeekFrom::Start(committed))?;
    }
    Ok(())
}

// Return the complete prefix and whether an unterminated tail followed.
fn scan<T: DeserializeOwned>(
    input: impl Read,
    mut accept: impl FnMut(T),
) -> io::Result<(u64, bool)> {
    let mut reader = BufReader::new(input);
    let mut line = Vec::new();
    let mut committed = 0_u64;
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            return Ok((committed, false));
        }
        if !line.ends_with(b"\n") {
            return Ok((committed, true));
        }
        let row: Row<T> = serde_json::from_slice(&line)
            .map_err(|err| invalid(format!("invalid journal row at byte {committed}: {err}")))?;
        if row.version != VERSION {
            return Err(invalid(format!(
                "unsupported journal version {} at byte {committed}",
                row.version
            )));
        }
        accept(row.record);
        committed += line.len() as u64;
    }
}

// Compare the complete uncompressed byte stream before removing either copy.
fn verify(plain: &mut File, compressed: impl Read) -> io::Result<()> {
    plain.rewind()?;
    let mut decoder = zstd::stream::read::Decoder::new(compressed)?;
    let mut raw = [0; 8192];
    let mut decoded = [0; 8192];
    loop {
        let count = plain.read(&mut raw)?;
        if count == 0 {
            if decoder.read(&mut decoded)? == 0 {
                return Ok(());
            }
            return Err(invalid("journal archive has trailing data"));
        }
        decoder.read_exact(&mut decoded[..count])?;
        if raw[..count] != decoded[..count] {
            return Err(invalid("journal and archive disagree"));
        }
    }
}

fn publish(dir: &Path, output: NamedTempFile, to: &Path, from: &Path) -> io::Result<File> {
    output.as_file().sync_all()?;
    let file = output.persist_noclobber(to).map_err(|err| err.error)?;
    sync_directory(dir)?;
    fs::remove_file(from)?;
    sync_directory(dir)?;
    Ok(file)
}

pub(super) fn sync_directory(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

// A concurrently forked subprocess can still hold a duplicate descriptor
// until exec. Explicitly release the OS lock before closing the writer.
pub(super) struct WriterLock(File);

impl Drop for WriterLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub(super) fn acquire(dir: &Path) -> io::Result<WriterLock> {
    acquire_inner(dir, true)
}

fn acquire_inner(dir: &Path, create: bool) -> io::Result<WriterLock> {
    let lock = open_file(&dir.join(LOCK), true, create)?;
    match lock.try_lock() {
        Ok(()) => Ok(WriterLock(lock)),
        Err(fs::TryLockError::WouldBlock) => Err(io::Error::new(
            ErrorKind::WouldBlock,
            "this PolyAct process already has a writer",
        )),
        Err(fs::TryLockError::Error(err)) => Err(err),
    }
}

// All filenames below the caller's process directory are fixed. Reject links,
// junctions and special files rather than following them on recovery or cleanup.
fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

pub(super) fn prepare_directory(dir: &Path, create: bool) -> io::Result<()> {
    if dir.file_name().is_none() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "missing process directory name",
        ));
    }
    if dir.components().any(|part| part == Component::ParentDir) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "invalid process directory",
        ));
    }
    let mut path = PathBuf::new();
    for part in dir.components() {
        path.push(part);
        if !matches!(part, Component::Normal(_)) {
            continue;
        }
        let metadata = match fs::symlink_metadata(&path) {
            Err(err) if create && err.kind() == ErrorKind::NotFound => {
                let mut builder = fs::DirBuilder::new();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt;
                    builder.mode(0o700);
                }
                match builder.create(&path) {
                    Ok(()) => {
                        let parent = path
                            .parent()
                            .filter(|p| !p.as_os_str().is_empty())
                            .unwrap_or(Path::new("."));
                        sync_directory(parent)?;
                    }
                    Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
                    Err(err) => return Err(err),
                }
                fs::symlink_metadata(&path)?
            }
            result => result?,
        };
        if linked(&metadata) || !metadata.is_dir() {
            return Err(invalid(format!(
                "unsafe process directory: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

fn existing(path: &Path, writable: bool) -> io::Result<Option<File>> {
    match open_file(path, writable, false) {
        Ok(file) => Ok(Some(file)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// The directory is private until the complete fork has been validated and
/// renamed. Use one durability barrier for its entire inherited prefix.
pub(super) fn seed(dir: &Path, records: &[impl Serialize]) -> io::Result<()> {
    prepare_directory(dir, true)?;
    let _lock = acquire(dir)?;
    let mut file = io::BufWriter::new(create_file(&dir.join(PLAIN))?);
    for record in records {
        serde_json::to_writer(
            &mut file,
            &Row {
                version: VERSION,
                record,
            },
        )
        .map_err(invalid)?;
        file.write_all(b"\n")?;
    }
    file.flush()?;
    file.get_ref().sync_all()?;
    sync_directory(dir)
}

fn create_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

pub(super) fn open_file(path: &Path, writable: bool, create: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options
        .read(true)
        .write(writable)
        .create(create)
        .truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || linked(&metadata) {
        return Err(invalid("expected a regular journal file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() != 1 {
            return Err(invalid("journal files cannot have hard links"));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::GetFileInformationByHandle;
        // SAFETY: BY_HANDLE_FILE_INFORMATION is an all-integer output structure.
        let mut info = unsafe { std::mem::zeroed() };
        // SAFETY: file owns the handle and info is writable for this call.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if info.nNumberOfLinks != 1 {
            return Err(invalid("journal files cannot have hard links"));
        }
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    type Numbers = Journal<u64>;

    fn make_cold(dir: &Path) -> io::Result<()> {
        let earlier = SystemTime::now() - COLD_AGE - Duration::from_secs(60);
        OpenOptions::new()
            .write(true)
            .open(dir.join(PLAIN))?
            .set_modified(earlier)
    }

    #[test]
    fn lock_covers_all_record_types_until_drop() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path().join("processes").join("example");
        let (mut journal, rows) = Journal::<String>::open(&dir)?;
        assert!(rows.is_empty());
        journal.append(&"one\ntwo".to_string())?;
        assert!(matches!(
            Numbers::open(&dir),
            Err(error) if error.kind() == ErrorKind::WouldBlock
        ));
        drop(journal);
        let (mut reopened, rows) = Journal::<String>::open(&dir)?;
        assert_eq!(rows, ["one\ntwo"]);
        reopened.append(&"three".to_string())?;
        drop(reopened);
        assert_eq!(Journal::<String>::open(&dir)?.1, ["one\ntwo", "three"]);
        Ok(())
    }

    #[test]
    fn releasing_writer_does_not_depend_on_inherited_descriptors_closing() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let (journal, _) = Numbers::open(dir.path())?;
        let duplicate = journal._lock.0.try_clone()?;
        assert!(Numbers::open(dir.path()).is_err());
        drop(journal);
        let (_next, _) = Numbers::open(dir.path())?;
        drop(duplicate);
        Ok(())
    }

    #[test]
    fn legacy_snapshot_ignores_only_unterminated_rows_without_repair() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        Numbers::open(dir)?.0.append(&9)?;
        fs::remove_file(dir.join(COMMITTED))?;
        let path = dir.join(PLAIN);
        let mut file = OpenOptions::new().append(true).open(&path)?;
        file.write_all(b"broken")?;
        let original = fs::read(&path)?;
        assert_eq!(Numbers::snapshot(dir)?, [9]);
        assert_eq!(original, fs::read(&path)?);
        assert!(!dir.join(COMMITTED).exists());
        file.write_all(b"\n")?;
        assert!(Numbers::snapshot(dir).is_err());
        Ok(())
    }

    #[test]
    fn torn_tail_is_removed_before_the_next_append() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let path = dir.join(PLAIN);
        Numbers::open(dir)?.0.append(&1)?;
        let good = fs::read(&path)?;
        for tail in [
            b"{\"version\":".as_slice(),
            b"{\"version\":1,\"record\":2}",
            &[0xe5, 0xad],
        ] {
            OpenOptions::new()
                .append(true)
                .open(&path)?
                .write_all(tail)?;
            let (journal, rows) = Numbers::open(dir)?;
            assert_eq!(rows, [1]);
            assert_eq!(fs::read(&path)?, good);
            drop(journal);
        }
        Numbers::open(dir)?.0.append(&3)?;
        assert_eq!(Numbers::open(dir)?.1, [1, 3]);
        Ok(())
    }

    #[test]
    fn invalid_or_future_rows_are_not_truncated() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let path = dir.join(PLAIN);
        Numbers::open(dir)?.0.append(&1)?;
        let good = fs::read(&path)?;
        for bad in [
            b"broken\n".as_slice(),
            b"\n",
            b"{\"version\":2,\"record\":9}\n",
            b"{\"version\":1,\"record\":\"wrong type\"}\n",
        ] {
            for after in [good.as_slice(), b"partial", b""] {
                let original = [good.as_slice(), bad, after].concat();
                fs::write(&path, &original)?;
                assert!(matches!(
                    Numbers::open(dir),
                    Err(error) if error.kind() == ErrorKind::InvalidData
                ));
                assert_eq!(fs::read(&path)?, original);
            }
        }
        Ok(())
    }

    #[test]
    fn failed_sync_requires_replay_and_cannot_duplicate_a_row() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let (mut writer, _) = Numbers::open(dir)?;
        writer.append(&1)?;
        let result = writer.append_with_sync(&2, |_| Err(io::Error::other("sync failed")));
        assert!(result.is_err());
        assert_eq!(Numbers::snapshot(dir)?, [1]);
        assert!(writer.append(&2).is_err());
        assert!(writer.append(&3).is_err());
        assert!(Numbers::open(dir).is_err());
        drop(writer);
        let (mut writer, rows) = Numbers::open(dir)?;
        assert_eq!(rows, [1, 2]);
        writer.append(&3)?;
        drop(writer);
        assert_eq!(Numbers::open(dir)?.1, [1, 2, 3]);
        Ok(())
    }

    #[test]
    fn serialization_failure_does_not_write_or_poison() -> io::Result<()> {
        use std::collections::BTreeMap;

        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        type Map = BTreeMap<(u8, u8), u8>;
        let (mut writer, _) = Journal::<Map>::open(dir)?;
        // JSON object keys cannot be tuples. Serialization fails before I/O.
        assert!(writer.append(&Map::from([((1, 2), 3)])).is_err());
        writer.append(&Map::new())?;
        drop(writer);
        assert_eq!(Journal::<Map>::open(dir)?.1, [Map::new()]);
        Ok(())
    }

    #[test]
    fn compress_only_idle_journals_and_restore_before_appending() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        assert!(!Numbers::compress_if_idle(dir)?);
        let (mut writer, _) = Numbers::open(dir)?;
        writer.append(&1)?;
        drop(writer);
        assert!(!Numbers::compress_if_idle(dir)?);
        make_cold(dir)?;
        let (writer, _) = Numbers::open(dir)?;
        assert!(!Numbers::compress_if_idle(dir)?);
        drop(writer);
        assert!(Numbers::compress_if_idle(dir)?);
        assert!(!dir.join(PLAIN).exists());
        assert!(dir.join(ARCHIVE).is_file());
        assert!(!Numbers::compress_if_idle(dir)?);
        assert_eq!(Numbers::snapshot(dir)?, [1]);
        assert!(!dir.join(PLAIN).exists());
        assert!(dir.join(ARCHIVE).is_file());
        let (mut reopened, rows) = Numbers::open(dir)?;
        assert_eq!(rows, [1]);
        assert!(!dir.join(ARCHIVE).exists());
        reopened.append(&2)?;
        drop(reopened);
        assert_eq!(Numbers::open(dir)?.1, [1, 2]);
        Ok(())
    }

    #[test]
    fn interrupted_publication_requires_two_identical_copies() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let plain = dir.join(PLAIN);
        let archive = dir.join(ARCHIVE);
        Numbers::open(dir)?.0.append(&7)?;
        let bytes = fs::read(&plain)?;
        make_cold(dir)?;
        assert!(Numbers::compress_if_idle(dir)?);
        let compressed = fs::read(&archive)?;
        fs::write(&plain, b"different")?;
        assert!(Numbers::open(dir).is_err());
        assert_eq!(fs::read(&archive)?, compressed);
        assert_eq!(fs::read(&plain)?, b"different");
        fs::write(&plain, &bytes)?;
        assert_eq!(Numbers::open(dir)?.1, [7]);
        assert!(!archive.exists());
        assert_eq!(fs::read(plain)?, bytes);
        Ok(())
    }

    #[test]
    fn failed_restore_preserves_the_archive() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let archive = dir.join(ARCHIVE);
        for bytes in [
            b"not zstd".to_vec(),
            zstd::stream::encode_all(io::empty(), 1)?,
            zstd::stream::encode_all(b"{\"version\":1,\"record\":1}".as_slice(), 1)?,
            zstd::stream::encode_all(b"broken\n".as_slice(), 1)?,
        ] {
            fs::write(&archive, &bytes)?;
            assert!(Numbers::open(dir).is_err());
            assert_eq!(fs::read(&archive)?, bytes);
            assert!(!dir.join(PLAIN).exists());
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn private_paths_never_write_through_links() -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir()?;
        let dir = temp.path().join("private");
        let outside = temp.path().join("outside");
        fs::write(&outside, b"untouched")?;
        Numbers::open(&dir)?.0.append(&1)?;
        for path in [&dir, &dir.join(PLAIN), &dir.join(LOCK)] {
            assert_eq!(fs::metadata(path)?.permissions().mode() & 0o077, 0);
        }
        for name in [PLAIN, LOCK, ARCHIVE] {
            let path = dir.join(name);
            if path.exists() {
                fs::remove_file(&path)?;
            }
            symlink(&outside, &path)?;
            assert!(Numbers::open(&dir).is_err());
            fs::remove_file(path)?;
        }
        fs::hard_link(&outside, dir.join(PLAIN))?;
        assert!(Numbers::open(&dir).is_err());
        assert_eq!(fs::read(&outside)?, b"untouched");
        let alias = temp.path().join("alias");
        symlink(&dir, &alias)?;
        assert!(Numbers::open(&alias.join("subdir")).is_err());
        assert!(!dir.join("subdir").exists());
        Ok(())
    }
}

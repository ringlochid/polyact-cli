//! Copy only literal, ignored files the project opted in to carrying.
//! Validate each component before traversing it on either side.

use super::git;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

fn unsafe_path(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("unsafe worktree path: {}", path.display()),
    )
}

fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Junctions and other reparse points need not report is_symlink().
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.is_symlink()
}

pub(super) fn check_directory(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() || linked(&meta) {
        return Err(unsafe_path(path));
    }
    Ok(())
}

fn regular_file(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if linked(&meta) || !meta.is_file() => Err(unsafe_path(path)),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn open_source(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || linked(&meta) {
        return Err(unsafe_path(path));
    }
    Ok(file)
}

fn checked_path(root: &Path, name: &str, create_parents: bool) -> io::Result<PathBuf> {
    // Check the whole name before skipping a missing optional directory.
    if name.split('/').any(|part| {
        part.is_empty()
            || part.ends_with(['.', ' '])
            || part.contains([':', '\\', '*', '?', '[', ']', '\0'])
            || part.eq_ignore_ascii_case(".git")
            || part.eq_ignore_ascii_case("git~1")
    }) {
        return Err(unsafe_path(Path::new(name)));
    }
    let mut path = root.to_path_buf();
    let mut parts = name.split('/').peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        if parts.peek().is_some() {
            if create_parents {
                match fs::create_dir(&path) {
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                    result => result?,
                }
            }
            check_directory(&path)?;
        }
    }
    Ok(path)
}

pub(super) fn selected(source: &Path) -> io::Result<BTreeSet<String>> {
    let manifest = source.join(".worktreeinclude");
    let mut selection = BTreeSet::new();
    if !regular_file(&manifest)? {
        return Ok(selection);
    }
    let mut contents = String::new();
    open_source(&manifest)?.read_to_string(&mut contents)?;
    for line in contents.lines() {
        let name = line.trim();
        if name.is_empty() || name.starts_with('#') {
            continue;
        }
        let path = match checked_path(source, name, false) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            result => result?,
        };
        if regular_file(&path)? && git::query(source, &["check-ignore", "-q", "--", name])? {
            selection.insert(name.to_owned());
        }
    }
    Ok(selection)
}

// Keep progress beside this checkout's Git metadata, outside project files.
fn marker(target: &Path) -> io::Result<PathBuf> {
    let path = git::run(
        target,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "polyact-include.pending",
        ],
    )?;
    Ok(PathBuf::from(path))
}

pub(super) fn begin(target: &Path, owner: &str) -> io::Result<PathBuf> {
    let path = marker(target)?;
    let mut file = fs::File::create_new(&path)?;
    file.write_all(owner.as_bytes())?;
    file.sync_all()?;
    Ok(path)
}

pub(super) fn pending(target: &Path, owner: &str) -> io::Result<Option<PathBuf>> {
    let path = marker(target)?;
    if !regular_file(&path)? {
        return Ok(None);
    }
    let mut recorded = String::new();
    open_source(&path)?
        .take(1024)
        .read_to_string(&mut recorded)?;
    if recorded != owner {
        return Err(io::Error::other("workspace initialization owner changed"));
    }
    Ok(Some(path))
}

pub(super) fn copy_files(
    source: &Path,
    target: &Path,
    files: &BTreeSet<String>,
    resume: bool,
) -> io::Result<()> {
    for name in files {
        let from = checked_path(source, name, false)?;
        if !regular_file(&from)? {
            continue;
        }
        let to = checked_path(target, name, true)?;
        if resume && regular_file(&to)? && git::query(target, &["check-ignore", "-q", "--", name])?
        {
            // Already published or edited by the user. Neither case allows
            // replacing the file, even when the shared copy has changed.
            continue;
        }
        let mut input = open_source(&from)?;
        // A failed copy must never leave an apparently complete destination.
        let parent = to.parent().ok_or_else(|| unsafe_path(&to))?;
        let mut output = tempfile::NamedTempFile::new_in(parent)?;
        io::copy(&mut input, &mut output)?;
        output
            .as_file()
            .set_permissions(input.metadata()?.permissions())?;
        output.as_file().sync_all()?;
        output.persist_noclobber(&to).map_err(|error| error.error)?;
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn check_removal(root: &Path) -> io::Result<()> {
    // Never ask a recursive deletion routine to traverse a junction, even
    // if Git did not report it as untracked.
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let meta = fs::symlink_metadata(entry.path())?;
            if linked(&meta) {
                return Err(unsafe_path(&entry.path()));
            }
            if meta.is_dir() {
                pending.push(entry.path());
            }
        }
    }
    Ok(())
}

use super::*;
use crate::collect_runtime_db_backups;
use polyact_utils_absolute_path::test_support::PathExt;
use tempfile::TempDir;

fn fixture(root: &TempDir) -> io::Result<(PathBuf, Vec<PathBuf>)> {
    let db = root.path().join("owner.sqlite");
    let mut paths = Vec::new();
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let path = root.path().join(format!("owner.sqlite{suffix}"));
        fs::write(&path, format!("corrupt{suffix}"))?;
        paths.push(path);
    }
    Ok((db, paths))
}

#[tokio::test]
async fn pool_open_finishes_interrupted_backup_before_recreating_the_database() -> anyhow::Result<()>
{
    let root = tempfile::tempdir()?;
    let (db, paths) = fixture(&root)?;
    let (plan, guard) = prepare(&db)?;
    let dir = root.path().join(BACKUP_DIR_NAME).join(&plan.directory);
    // Emulate a crash while retiring the original names. All four backup
    // links must exist before even the first unlink.
    for path in &paths {
        same_file(path, &dir.join(file_name(path)?))?;
    }
    fs::remove_file(&paths[3])?;
    drop(guard);
    let sqlite = crate::SqliteConfig::new_for_testing(root.path().abs());
    let (pool, report) = collect_runtime_db_backups(sqlite.open_read_write_pool(&db)).await;
    pool?.close().await;
    assert_eq!(report.len(), 4);
    for (backup, suffix) in report.iter().zip(["", "-wal", "-shm", "-journal"]) {
        assert_eq!(
            fs::read_to_string(&backup.backup_path)?,
            format!("corrupt{suffix}")
        );
    }
    assert!(!marker(&db).try_exists()?);
    assert!(resume(&db)?.is_none());
    assert!(db.is_file());
    Ok(())
}

#[test]
fn a_recreated_sidecar_blocks_the_whole_cutover_without_overwriting_it() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let (db, paths) = fixture(&root)?;
    let (plan, guard) = prepare(&db)?;
    drop(guard);
    let dir = root.path().join(BACKUP_DIR_NAME).join(&plan.directory);
    fs::remove_file(&paths[2])?;
    fs::write(&paths[2], "other owner")?;
    assert!(resume(&db).is_err());
    assert!(marker(&db).is_file());
    assert_eq!(fs::read_to_string(&paths[2])?, "other owner");
    assert_eq!(
        fs::read_to_string(dir.join("owner.sqlite-shm"))?,
        "corrupt-shm"
    );
    assert!(paths.iter().all(|path| path.is_file()));
    Ok(())
}

#[test]
fn a_copied_or_redirected_recovery_marker_is_not_authority_to_remove_files() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let (db, paths) = fixture(&root)?;
    let (plan, guard) = prepare(&db)?;
    drop(guard);
    let manifest = root
        .path()
        .join(BACKUP_DIR_NAME)
        .join(&plan.directory)
        .join(MANIFEST);
    fs::remove_file(marker(&db))?;
    fs::copy(&manifest, marker(&db))?;
    assert!(resume(&db).is_err());
    fs::write(
        marker(&db),
        r#"{"version":1,"database":"owner.sqlite","directory":"../other","present":[true,true,true,true]}"#,
    )?;
    assert!(resume(&db).is_err());
    assert!(paths.iter().all(|path| path.is_file()));
    Ok(())
}

#[cfg(unix)]
#[test]
fn unexpected_sidecar_link_never_moves_the_original_or_target() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let (db, paths) = fixture(&root)?;
    let external = root.path().join("unrelated");
    fs::write(&external, "unrelated")?;
    fs::remove_file(&paths[1])?;
    std::os::unix::fs::symlink(&external, &paths[1])?;
    assert!(backup(&db).is_err());
    assert!(db.is_file());
    assert!(!marker(&db).try_exists()?);
    assert_eq!(fs::read_to_string(&external)?, "unrelated");
    Ok(())
}

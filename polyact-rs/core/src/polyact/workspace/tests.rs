use super::Workspaces;
use super::git;
use crate::polyact::state::Change;
use crate::polyact::state::Event;
use crate::polyact::state::SendEntry;
use crate::polyact::state::Status;
use crate::polyact::state::View;
use crate::polyact::state::Wake;
use pretty_assertions::assert_eq;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use tempfile::TempDir;

struct Project {
    _temp: TempDir,
    repo: PathBuf,
    home: PathBuf,
}

impl Project {
    fn new() -> io::Result<Self> {
        let temp = tempfile::tempdir()?;
        let root = dunce::canonicalize(temp.path())?;
        let repo = root.join("project with spaces");
        fs::create_dir_all(repo.join("src"))?;
        git::run(
            &repo,
            &["init", "-q", "--template=", "--initial-branch=main"],
        )?;
        git::run(&repo, &["config", "--local", "core.autocrlf", "false"])?;
        fs::write(repo.join("src/item"), "base\n")?;
        fs::write(repo.join(".gitignore"), "cache/\nlocal.conf\n")?;
        git::run(&repo, &["add", "--", "src/item", ".gitignore"])?;
        commit(&repo)?;
        Ok(Self {
            _temp: temp,
            repo,
            home: root.join("app data"),
        })
    }

    fn open(&self) -> io::Result<Workspaces> {
        Workspaces::new(&self.repo, "test-process", &self.home)
    }
}

#[test]
fn custom_pool_reuses_and_cleans_existing_default_checkouts() -> io::Result<()> {
    let project = Project::new()?;
    let old = project.open()?.ensure("w1")?;
    let mut pool = polyact_worktree::WorktreeSettings::for_cli(&project.home, None)
        .map_err(io::Error::other)?;
    pool.root = project.home.join("custom pool");
    let spaces = project.open()?.with_pool(pool.clone());
    assert_eq!(spaces.ensure("w1")?, old);
    let new = spaces.ensure("w2")?;
    assert!(new.starts_with(&pool.root));
    assert_eq!(spaces.ensure("w2")?, new);
    spaces.remove_if_merged("w1")?;
    assert!(!old.exists());
    assert!(new.exists());
    Ok(())
}

// Only the fixtures create commits or merge branches.
fn commit(repo: &Path) -> io::Result<()> {
    git::run(
        repo,
        &[
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "-q",
            "-m",
            "fixture",
        ],
    )?;
    Ok(())
}

fn view_with_threads(threads: &[&str]) -> View {
    let mut view = View::default();
    view.apply(Change::Commit {
        wake: Wake {
            id: "S1".into(),
            sends: threads
                .iter()
                .enumerate()
                .map(|(index, &thread)| SendEntry {
                    images: Vec::new(),
                    node: format!("#{}", index + 1),
                    thread: thread.into(),
                    title: "inspect".into(),
                    text: "inspect".into(),
                    steer: false,
                    opens: Some("w1".into()),
                })
                .collect(),
            ..Wake::default()
        },
    });
    view
}

fn idle_view() -> View {
    let mut view = view_with_threads(&["A"]);
    view.queue.clear();
    view.nodes["#1"].status = Status::Merged;
    view
}

#[test]
fn active_workspaces_exclude_main_and_idle_and_deduplicate_threads() {
    let mut view = view_with_threads(&["A", "B", "C", "D"]);
    view.threads["C"].workspace = "w2".into();
    view.threads["D"].workspace = "main".into();
    view.nodes["#3"].status = Status::Merged;
    view.queue.retain(|id| id != "#3");
    let idle = Workspaces::idle(&view, &HashSet::new());
    assert_eq!(idle, ["w2"]);
    assert_eq!(Workspaces::active(&view, &idle), ["w1"]);
    let idle = Workspaces::idle(&view, &HashSet::from(["C".to_string()]));
    assert_eq!(Workspaces::active(&view, &idle), ["w1", "w2"]);
}

#[test]
fn snapshot_shows_branch_and_merge_state_without_creating_or_cleaning_a_checkout() -> io::Result<()>
{
    let p = Project::new()?;
    let spaces = p.open()?;
    let first = spaces.ensure("w1")?;
    let second = spaces.ensure("w2")?;
    let head = spaces.head("main")?.unwrap();
    fs::write(second.join("sensitive-file"), "sensitive-contents")?;
    let notes = spaces.snapshot(vec![
        "w2".into(),
        "w1".into(),
        "w2".into(),
        "main".into(),
        "w3".into(),
    ]);
    assert_eq!(
        notes,
        vec![
            format!(
                "Workspace w1: branch polyact-test-process/w1, HEAD {}, no unmerged changes.",
                &head[..12]
            ),
            format!(
                "Workspace w2: branch polyact-test-process/w2, HEAD {}, has unmerged changes.",
                &head[..12]
            ),
            "Workspace w3: no registered checkout yet.".to_string(),
        ]
    );
    assert!(first.is_dir());
    assert_eq!(
        fs::read_to_string(second.join("sensitive-file"))?,
        "sensitive-contents"
    );
    assert_eq!(spaces.head("w3")?, None);
    git::run(&second, &["add", "--", "sensitive-file"])?;
    commit(&second)?;
    let updated = spaces.head("w2")?.unwrap();
    assert_ne!(updated, head);
    let notes = spaces.snapshot(vec!["w2".into()]);
    assert!(notes[0].contains(&updated[..12]));
    assert!(notes[0].contains("has unmerged changes"));
    assert_eq!(spaces.head("main")?, Some(head));
    Ok(())
}

#[test]
fn snapshot_does_not_expose_a_foreign_branch_or_invalid_workspace_input() -> io::Result<()> {
    let p = Project::new()?;
    let spaces = p.open()?;
    let first = spaces.ensure("w1")?;
    git::run(&first, &["branch", "-m", "unrelated-branch"])?;
    let notes = spaces.snapshot(vec!["w1".into(), "w2\ninjected".into()]);
    assert_eq!(
        notes,
        [
            "Workspace w1: status unavailable.",
            "Workspace status unavailable: invalid workspace identifier.",
        ]
    );
    assert_eq!(
        git::run(&first, &["branch", "--show-current"])?,
        "unrelated-branch"
    );
    Ok(())
}

#[test]
fn non_git_and_unborn_directories_only_have_the_shared_copy() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let repo = dunce::canonicalize(tmp.path())?;
    for init in [false, true] {
        if init {
            git::run(&repo, &["init", "-q", "--template="])?;
        }
        let spaces = Workspaces::new(&repo, "example", &repo.join("home"))?;
        assert!(!spaces.isolated());
        assert_eq!(spaces.ensure("main")?, repo);
        assert_eq!(spaces.head("main")?, None);
        assert!(spaces.ensure("w1").is_err());
        assert!(spaces.snapshot(vec!["main".into(), "w1".into()]).is_empty());
        assert!(!repo.join("home").exists());
    }
    Ok(())
}

#[test]
fn fork_reusing_a_thread_starts_from_main_and_preserves_the_source_checkout() -> io::Result<()> {
    let p = Project::new()?;
    let source = p.open()?;
    let original = source.ensure("w1")?;
    fs::write(original.join("src/item"), "unmerged\n")?;
    git::run(&original, &["add", "src/item"])?;
    commit(&original)?;
    fs::write(original.join("pending"), "source only")?;

    let mut view = idle_view();
    view.reset_for_fork(&[], 100);
    let child = Workspaces::new(&p.repo, "forked-process", &p.home)?;
    assert!(child.inspect("w1")?.is_none());
    view.apply(Change::Commit {
        wake: Wake {
            id: "S2".into(),
            sends: vec![SendEntry {
                node: "#2".into(),
                thread: "A".into(),
                text: "continue".into(),
                title: "inspect".into(),
                opens: None,
                steer: false,
                images: Vec::new(),
            }],
            ..Default::default()
        },
    });
    let checkout = child.ensure(&view.threads["A"].workspace)?;
    assert_ne!(checkout, original);
    assert_eq!(fs::read_to_string(checkout.join("src/item"))?, "base\n");
    assert!(!checkout.join("pending").exists());
    assert_eq!(child.head("w1")?, source.head("main")?);
    assert!(source.inspect("w1")?.unwrap().unmerged);
    assert_eq!(fs::read_to_string(original.join("pending"))?, "source only");
    for reader in [None, Some("A")] {
        let table = crate::polyact::render::state_table(&view, reader, 101);
        assert!(table.contains("without the source's unmerged work"));
    }
    Ok(())
}

#[test]
fn same_prefix_processes_keep_independent_workspaces_and_reopen_legacy_branches() -> io::Result<()>
{
    let p = Project::new()?;
    let first_id = "019fedcb-0001-7000-8000-000000000001";
    let second_id = "019fedcb-0002-7000-8000-000000000002";
    let first = Workspaces::new(&p.repo, first_id, &p.home)?;
    let second = Workspaces::new(&p.repo, second_id, &p.home)?;
    let a = first.ensure("w1")?;
    let b = second.ensure("w1")?;
    assert_ne!(a, b);
    assert_eq!(
        git::run(&a, &["branch", "--show-current"])?,
        format!("polyact-{first_id}/w1")
    );
    assert_eq!(
        git::run(&b, &["branch", "--show-current"])?,
        format!("polyact-{second_id}/w1")
    );
    // Restore an old branch spelling without changing its full owner record.
    git::run(&a, &["branch", "-m", "polyact-019fedcb/w1"])?;
    let reopened = Workspaces::new(&p.repo, first_id, &p.home)?;
    assert_eq!(reopened.ensure("w1")?, a);
    assert_eq!(second.ensure("w1")?, b);
    assert!(second.cleanup(&idle_view(), &HashSet::new())?.is_empty());
    assert!(!b.exists());
    assert!(a.exists());
    assert!(reopened.cleanup(&idle_view(), &HashSet::new())?.is_empty());
    assert!(!a.exists());
    Ok(())
}

#[test]
fn checkout_is_lazy_keeps_the_subdirectory_and_reopens_on_its_own_branch() -> io::Result<()> {
    let p = Project::new()?;
    let src = p.repo.join("src");
    let spaces = Workspaces::new(&src, "test-process", &p.home)?;
    assert!(spaces.isolated());
    assert_eq!(spaces.ensure("main")?, src);
    assert!(!p.home.exists());
    fs::write(src.join("item"), "user edits")?;
    fs::write(src.join("scratch"), "local")?;
    let dir = spaces.ensure("w1")?;
    assert_eq!(dir.file_name().unwrap(), "src");
    assert_eq!(fs::read_to_string(dir.join("item"))?, "base\n");
    assert!(!dir.join("scratch").exists());
    assert_eq!(spaces.head("w1")?, spaces.head("main")?);
    assert_eq!(
        git::run(&dir, &["branch", "--show-current"])?,
        "polyact-test-process/w1"
    );
    let reopened = Workspaces::new(&src, "test-process", &p.home)?;
    assert_eq!(reopened.ensure("w1")?, dir);
    assert!(reopened.cleanup(&idle_view(), &HashSet::new())?.is_empty());
    assert!(!dir.exists());
    assert_eq!(fs::read_to_string(src.join("item"))?, "user edits");
    assert_eq!(fs::read_to_string(src.join("scratch"))?, "local");
    assert_eq!(reopened.inspect("w1")?, None);
    assert_ne!(reopened.ensure("w1")?, src);
    Ok(())
}

#[test]
fn interrupted_include_retries_only_missing_files_and_preserves_user_edits() -> io::Result<()> {
    let p = Project::new()?;
    let cache = p.repo.join("cache");
    fs::create_dir(&cache)?;
    fs::write(cache.join("z.txt"), "tracked in HEAD")?;
    git::run(&p.repo, &["add", "-f", "--", "cache/z.txt"])?;
    commit(&p.repo)?;
    // The file is now ignored in main, but still tracked in a fresh checkout.
    // It deterministically fails after the earlier alphabetic copy.
    git::run(&p.repo, &["rm", "--cached", "--", "cache/z.txt"])?;
    fs::write(cache.join("a.txt"), "initial copy")?;
    let manifest = p.repo.join(".worktreeinclude");
    fs::write(&manifest, "cache/a.txt\ncache/z.txt\n")?;
    let spaces = p.open()?;
    assert!(spaces.ensure("w1").is_err());
    let tree = spaces.existing("w1")?.expect("owned partial checkout");
    let local = tree.root.join("cache");
    assert_eq!(fs::read_to_string(local.join("a.txt"))?, "initial copy");
    fs::write(local.join("a.txt"), "user edit")?;
    assert!(
        p.open()?.ensure("w1").is_err(),
        "tracked conflict still present"
    );
    assert_eq!(fs::read_to_string(local.join("z.txt"))?, "tracked in HEAD");
    fs::write(cache.join("b.txt"), "missing copy")?;
    fs::write(&manifest, "cache/a.txt\ncache/b.txt\n")?;
    assert_eq!(p.open()?.ensure("w1")?, tree.cwd);
    assert_eq!(fs::read_to_string(local.join("a.txt"))?, "user edit");
    assert_eq!(fs::read_to_string(local.join("b.txt"))?, "missing copy");
    assert_eq!(fs::read_to_string(cache.join("a.txt"))?, "initial copy");
    fs::write(&manifest, "../invalid-after-initialization")?;
    assert_eq!(p.open()?.ensure("w1")?, tree.cwd);
    Ok(())
}

#[test]
fn includes_only_explicit_ignored_files_and_preserves_edited_copies() -> io::Result<()> {
    let p = Project::new()?;
    fs::create_dir(p.repo.join("cache"))?;
    fs::write(p.repo.join("cache/settings.txt"), "private")?;
    fs::write(p.repo.join("cache/other"), "ignored")?;
    fs::write(p.repo.join("scratch"), "untracked")?;
    fs::write(p.repo.join("src/item"), "uncommitted")?;
    fs::write(
        p.repo.join(".worktreeinclude"),
        "# local build settings\r\ncache/settings.txt\r\ncache/settings.txt\nscratch\nsrc/item\nmissing/optional\n",
    )?;
    let spaces = p.open()?;
    let dir = spaces.ensure("w1")?;
    assert!(!dir.join("cache/other").exists());
    assert!(!dir.join("scratch").exists());
    assert_eq!(fs::read_to_string(dir.join("src/item"))?, "base\n");
    assert_eq!(
        fs::read_to_string(dir.join("cache/settings.txt"))?,
        "private"
    );
    fs::write(dir.join("cache/settings.txt"), "edited")?;
    assert!(!spaces.cleanup(&idle_view(), &HashSet::new())?.is_empty());
    assert_eq!(
        fs::read_to_string(dir.join("cache/settings.txt"))?,
        "edited"
    );
    assert_eq!(
        fs::read_to_string(p.repo.join("cache/settings.txt"))?,
        "private"
    );
    Ok(())
}

#[test]
fn refuses_traversal_and_preserves_unrelated_branches() -> io::Result<()> {
    let p = Project::new()?;
    let spaces = p.open()?;
    for name in [
        "../file",
        "/tmp/file",
        "C:/file",
        r"..\file",
        ".GiT/config",
        "src/../file",
        "cache/*",
    ] {
        fs::write(p.repo.join(".worktreeinclude"), name)?;
        assert!(spaces.ensure("w1").is_err(), "{name}");
    }
    assert!(!p.home.exists());
    fs::remove_file(p.repo.join(".worktreeinclude"))?;
    for name in ["w0", "../w1", "-f", "w1/next"] {
        assert!(spaces.ensure(name).is_err());
    }
    git::run(&p.repo, &["branch", "polyact-test-process/w1"])?;
    assert!(spaces.ensure("w1").is_err());
    assert!(git::query(
        &p.repo,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            "refs/heads/polyact-test-process/w1"
        ]
    )?);
    Ok(())
}

#[cfg(unix)]
#[test]
fn never_follows_linked_files_parents_or_include_lists() -> io::Result<()> {
    use std::os::unix::fs::symlink;
    let p = Project::new()?;
    let spaces = p.open()?;
    let marker = p.repo.join(".worktreeinclude");
    let saved = p.repo.join("src/item");
    symlink(&saved, p.repo.join("local.conf"))?;
    symlink(p.repo.join("src"), p.repo.join("cache"))?;
    for name in ["local.conf", "cache/item"] {
        fs::write(&marker, name)?;
        assert!(spaces.ensure("w1").is_err());
    }
    fs::remove_file(&marker)?;
    symlink(&saved, &marker)?;
    assert!(spaces.ensure("w1").is_err());
    assert_eq!(fs::read_to_string(saved)?, "base\n");
    Ok(())
}

#[test]
fn any_user_of_a_workspace_keeps_it_across_wakes() -> io::Result<()> {
    let p = Project::new()?;
    let spaces = p.open()?;
    let dir = spaces.ensure("w1")?;
    let mut view = view_with_threads(&["A", "B"]);
    view.nodes["#1"].status = Status::Merged;
    for status in [Status::Queued, Status::Running, Status::Uncommitted] {
        view.nodes["#2"].status = status;
        spaces.cleanup(&view, &HashSet::new())?;
        assert!(dir.exists());
    }
    view.queue.clear();
    view.nodes["#2"].status = Status::Merged;
    spaces.cleanup(&view, &HashSet::from(["B".to_string()]))?;
    assert!(dir.exists());
    view.pending.push_back(Event::CommandDone {
        thread: "A".into(),
        text: "finished".into(),
    });
    spaces.cleanup(&view, &HashSet::new())?;
    assert!(dir.exists());
    view.pending.clear();
    assert!(spaces.cleanup(&view, &HashSet::new())?.is_empty());
    assert!(!dir.exists());
    Ok(())
}

#[test]
fn checkout_survives_untracked_staged_and_unmerged_work_until_manual_merge() -> io::Result<()> {
    let p = Project::new()?;
    let spaces = p.open()?;
    let dir = spaces.ensure("w1")?;
    let view = idle_view();
    let protected = || -> io::Result<()> {
        assert!(spaces.inspect("w1")?.unwrap().unmerged);
        assert!(!spaces.cleanup(&view, &HashSet::new())?.is_empty());
        assert_eq!(spaces.ensure("w1")?, dir);
        Ok(())
    };
    fs::write(dir.join("new"), "on the branch")?;
    protected()?;
    git::run(&dir, &["add", "--", "new"])?;
    protected()?;
    commit(&dir)?;
    protected()?;
    assert!(!p.repo.join("new").exists());
    git::run(&p.repo, &["merge", "--ff-only", "polyact-test-process/w1"])?;
    assert!(!spaces.inspect("w1")?.unwrap().unmerged);
    assert!(spaces.cleanup(&view, &HashSet::new())?.is_empty());
    assert!(!dir.exists());
    assert_eq!(fs::read_to_string(p.repo.join("new"))?, "on the branch");
    Ok(())
}

#[test]
fn cleanup_preserves_merge_autostash_until_abort() -> io::Result<()> {
    let p = Project::new()?;
    let spaces = p.open()?;
    let dir = spaces.ensure("w1")?;
    fs::write(dir.join("new"), "squashed")?;
    git::run(&dir, &["add", "new"])?;
    commit(&dir)?;
    git::run(&p.repo, &["merge", "--squash", "polyact-test-process/w1"])?;
    // Ensure the squash commit has a distinct ID even with identical timestamps.
    git::run(
        &p.repo,
        &[
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "-qm",
            "squashed",
        ],
    )?;
    fs::write(dir.join("src/item"), "user edits")?;
    git::run(
        &dir,
        &[
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "merge",
            "--no-commit",
            "--autostash",
            "main",
        ],
    )?;
    assert!(git::run(&dir, &["status", "--porcelain"])?.is_empty());
    let saved = git::run(&dir, &["rev-parse", "--verify", "MERGE_AUTOSTASH"])?;
    let tree = spaces.existing("w1")?.unwrap();
    assert!(spaces.inspect("w1")?.unwrap().unmerged);
    spaces.cleanup(&idle_view(), &HashSet::new())?;
    assert!(
        spaces
            .manager
            .remove_owned(&tree, &spaces.owner("w1"))
            .is_err()
    );
    assert_eq!(
        git::run(&dir, &["rev-parse", "--verify", "MERGE_AUTOSTASH"])?,
        saved
    );
    git::run(&dir, &["merge", "--abort"])?;
    assert_eq!(fs::read_to_string(dir.join("src/item"))?, "user edits");
    Ok(())
}

#[test]
fn stale_checkout_identity_cannot_authorize_removal() -> io::Result<()> {
    let p = Project::new()?;
    let spaces = p.open()?;
    let dir = spaces.ensure("w1")?;
    let initial = spaces.existing("w1")?.unwrap();
    let owner = spaces.owner("w1");
    assert!(
        spaces
            .manager
            .remove_owned(&initial, "another-owner")
            .is_err()
    );
    fs::write(dir.join("new"), "more work")?;
    git::run(&dir, &["add", "new"])?;
    commit(&dir)?;
    assert!(spaces.manager.remove_owned(&initial, &owner).is_err());
    let updated = spaces.existing("w1")?.unwrap();
    git::run(&dir, &["branch", "-m", "renamed"])?;
    assert!(spaces.manager.remove_owned(&updated, &owner).is_err());
    assert_eq!(fs::read_to_string(dir.join("new"))?, "more work");
    Ok(())
}

#[test]
fn committed_squash_archives_the_branch_and_releases_the_slot() -> io::Result<()> {
    let p = Project::new()?;
    let spaces = Workspaces::new(&p.repo.join("src"), "test-process", &p.home)?;
    let dir = spaces.ensure("w1")?;
    fs::write(dir.join("item"), "first")?;
    git::run(&dir, &["add", "item"])?;
    commit(&dir)?;
    git::run(&dir, &["mv", "item", "moved file"])?;
    commit(&dir)?;
    let tip = spaces.head("w1")?.unwrap();
    let branch = "polyact-test-process/w1";
    git::run(&p.repo, &["merge", "--squash", branch])?;
    assert!(spaces.inspect("w1")?.unwrap().unmerged);
    // A partial squash kept the original path. Its deletion is still missing.
    git::run(
        &p.repo,
        &[
            "restore",
            "--source=HEAD",
            "--staged",
            "--worktree",
            "src/item",
        ],
    )?;
    commit(&p.repo)?;
    assert!(spaces.inspect("w1")?.unwrap().unmerged);
    git::run(&p.repo, &["rm", "src/item"])?;
    fs::write(p.repo.join("unrelated"), "other work")?;
    git::run(&p.repo, &["add", "unrelated"])?;
    commit(&p.repo)?;
    assert!(!spaces.inspect("w1")?.unwrap().unmerged);
    assert!(spaces.snapshot(vec!["w1".into()])[0].contains("no unmerged changes"));
    assert!(dir.exists());
    let archive = format!("polyact-archive/{branch}/{tip}");
    let notes = spaces.cleanup(&idle_view(), &HashSet::new())?;
    assert!(notes[0].contains(&archive));
    assert!(!dir.exists());
    assert_eq!(git::run(&p.repo, &["rev-parse", &archive])?, tip);
    spaces.ensure("w1")?;
    assert_eq!(spaces.head("w1")?, spaces.head("main")?);
    Ok(())
}

#[test]
fn relative_diff_config_cannot_hide_a_missing_change_outside_the_project() -> io::Result<()> {
    let p = Project::new()?;
    git::run(&p.repo, &["config", "diff.relative", "true"])?;
    let spaces = Workspaces::new(&p.repo.join("src"), "test-process", &p.home)?;
    let dir = spaces.ensure("w1")?;
    fs::write(dir.join("item"), "inside")?;
    fs::write(dir.join("../outside"), "outside")?;
    git::run(&dir, &["add", "--", "item", "../outside"])?;
    commit(&dir)?;
    fs::write(p.repo.join("src/item"), "inside")?;
    git::run(&p.repo, &["add", "src/item"])?;
    commit(&p.repo)?;
    assert!(spaces.inspect("w1")?.unwrap().unmerged);
    spaces.cleanup(&idle_view(), &HashSet::new())?;
    assert!(dir.exists());
    Ok(())
}

#[test]
fn edited_squash_requires_exact_confirmation_and_a_clean_idle_checkout() -> io::Result<()> {
    let p = Project::new()?;
    let spaces = p.open()?;
    let dir = spaces.ensure("w1")?;
    fs::write(dir.join("src/item"), "draft")?;
    git::run(&dir, &["add", "src/item"])?;
    commit(&dir)?;
    fs::write(p.repo.join("src/item"), "edited")?;
    git::run(&p.repo, &["add", "src/item"])?;
    commit(&p.repo)?;
    let tip = spaces.head("w1")?.unwrap();
    let receipt = format!("refs/polyact/integrated/polyact-test-process/w1/{tip}");
    assert!(spaces.inspect("w1")?.unwrap().unmerged);
    git::run(&p.repo, &["update-ref", &receipt, &tip])?;
    assert!(spaces.inspect("w1")?.unwrap().unmerged);
    git::run(&p.repo, &["update-ref", &receipt, "HEAD"])?;
    assert!(!spaces.inspect("w1")?.unwrap().unmerged);
    fs::write(dir.join("local.conf"), "keep")?;
    spaces.cleanup(&idle_view(), &HashSet::new())?;
    assert!(dir.join("local.conf").exists());
    fs::remove_file(dir.join("local.conf"))?;
    fs::write(dir.join("new"), "more work")?;
    assert!(spaces.inspect("w1")?.unwrap().unmerged);
    git::run(&dir, &["add", "new"])?;
    commit(&dir)?;
    assert!(spaces.inspect("w1")?.unwrap().unmerged);
    let next = spaces.head("w1")?.unwrap();
    let next_receipt = format!("refs/polyact/integrated/polyact-test-process/w1/{next}");
    git::run(&p.repo, &["update-ref", &next_receipt, "HEAD"])?;
    spaces.cleanup(&idle_view(), &HashSet::from(["A".into()]))?;
    assert!(dir.exists());
    spaces.cleanup(&idle_view(), &HashSet::new())?;
    assert!(!dir.exists());
    assert_eq!(
        git::run(&p.repo, &["rev-parse", &next_receipt])?,
        spaces.head("main")?.unwrap()
    );
    Ok(())
}

#[test]
fn refresh_checks_busy_and_idle_together_and_only_reclaims_a_verified_clean_checkout()
-> io::Result<()> {
    let project = Project::new()?;
    let ws = project.open()?;
    let busy = ws.ensure("w1")?;
    let dirty = ws.ensure("w2")?;
    let clean = ws.ensure("w3")?;
    fs::write(dirty.join("untracked"), "keep")?;
    let notes = ws.refresh(vec!["w1".into()], vec!["w2".into(), "w3".into()]);
    assert_eq!(notes.len(), 2);
    assert!(notes[0].starts_with("Workspace w1:"));
    assert!(notes[1].contains("w2") && notes[1].contains("unmerged changes"));
    assert!(busy.is_dir());
    assert_eq!(fs::read_to_string(dirty.join("untracked"))?, "keep");
    assert!(!clean.exists());
    Ok(())
}

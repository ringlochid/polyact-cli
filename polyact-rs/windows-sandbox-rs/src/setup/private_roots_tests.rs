//! These checks plan roots in an isolated directory. No sandbox users,
//! provisioning, real profile files or security descriptors are required.

use super::PrivateRoots;
use tempfile::TempDir;

#[test]
fn private_roots_block_account_homes_and_inheritable_ancestors() -> std::io::Result<()> {
    let fixture = TempDir::new()?;
    let profile = fixture.path().join("profile");
    let home = profile.join("AppData").join("Local").join("custom-home");
    std::fs::create_dir_all(&home)?;
    let policy = PrivateRoots::new(&home, Some(&profile));
    for path in [
        fixture.path().to_owned(),
        profile.clone(),
        profile.join("AppData"),
        home.clone(),
        home.join("auth.json"),
        home.join(".sandbox-secrets"),
        profile.join(".PolyAct"),
        profile.join(".polyact").join("aws_key"),
        profile.join(".POLYACT-cli"),
        profile.join(".codex").join("auth.json"),
        profile.join(".claude"),
        profile.join(".claude.json"),
        profile.join(".AWS"),
        profile.join(".ssh").join("config"),
    ] {
        assert!(!policy.allows(&path, false), "inheritable read: {path:?}");
        assert!(!policy.allows(&path, true), "inheritable write: {path:?}");
    }
    for path in [
        profile.join("Desktop").join("project"),
        profile.join(".polyact-source"),
        profile
            .join("AppData")
            .join("Local")
            .join("Programs")
            .join("Git"),
    ] {
        assert!(policy.allows(&path, false), "{path:?}");
    }
    Ok(())
}

#[test]
fn private_roots_keep_only_scoped_runtime_paths() -> std::io::Result<()> {
    let fixture = TempDir::new()?;
    let profile = fixture.path();
    let home = profile.join(".polyact-cli");
    std::fs::create_dir_all(&home)?;
    let policy = PrivateRoots::new(&home, Some(profile));
    for path in [
        home.join(".sandbox-bin"),
        home.join("tmp")
            .join("arg0-windows")
            .join("polyact-arg0Example"),
        home.join("processes").join("one").join("outputs"),
    ] {
        assert!(policy.allows(&path, false), "{path:?}");
        assert!(!policy.allows(&path, true), "{path:?}");
    }
    for path in [
        home.join("worktrees").join("abcd").join("repo"),
        profile
            .join(".codex")
            .join("worktrees")
            .join("abcd")
            .join("repo"),
    ] {
        assert!(policy.allows(&path, false));
        assert!(policy.allows(&path, true));
    }
    for path in [
        home.join("processes"),
        home.join("processes").join("one"),
        home.join("processes").join("one").join("journal.jsonl"),
        home.join("worktrees"),
        home.join("tmp"),
        home.join("tmp").join("arg0-windows"),
        home.join(".sandbox-bin-copy"),
        home.join(".sandbox"),
        profile
            .join(".codex")
            .join("processes")
            .join("one")
            .join("outputs"),
    ] {
        assert!(!policy.allows(&path, false), "{path:?}");
    }
    Ok(())
}

#[test]
fn private_roots_keep_packaged_executables_and_only_the_active_alias() -> std::io::Result<()> {
    let fixture = TempDir::new()?;
    let profile = fixture.path();
    let home = profile.join(".polyact-cli");
    let alias = home.join("tmp/arg0-windows/polyact-arg0Current");
    let stale = home.join("tmp/arg0-windows/polyact-arg0Other");
    let local = profile.join("AppData/Local");
    let package = local.join("Programs/PolyAct/releases/version");
    let exe = package.join("bin/polyact.exe");
    let rg = package.join("polyact-path/rg.exe");
    let git = local.join("Programs/Git");
    let pwsh = local.join("Programs/PowerShell/7");
    let untrusted = profile.join("unrelated-path");
    for file in [
        exe.clone(),
        rg.clone(),
        package.join("polyact-package.json"),
        git.join("cmd/git.exe"),
        pwsh.join("pwsh.exe"),
        alias.join("apply_patch.bat"),
        stale.join("apply_patch.bat"),
        untrusted.join("pwsh.exe"),
    ] {
        std::fs::create_dir_all(file.parent().expect("file parent"))?;
        std::fs::write(file, "")?;
    }
    let path = std::env::join_paths([&untrusted, &alias, &stale]).expect("fixture PATH");
    let roots = super::runtime_tools_for(&home, Some(&exe), Some(&path), Some(&local));
    for selected in [&exe, &rg, &git, &pwsh, &alias] {
        assert!(roots.contains(selected), "{selected:?}");
    }
    for denied in [&home, &local, &package, &stale, &untrusted] {
        assert!(!roots.contains(denied), "{denied:?}");
    }
    Ok(())
}

#[test]
fn private_roots_reject_a_junction_to_an_account_home() -> std::io::Result<()> {
    let fixture = TempDir::new()?;
    let profile = fixture.path().join("profile");
    let home = profile.join(".polyact-cli");
    let private = profile.join(".polyact");
    let alias = profile.join("documents");
    std::fs::create_dir_all(&private)?;
    let result = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&alias)
        .arg(&private)
        .output()?;
    assert!(result.status.success(), "{result:?}");
    let policy = PrivateRoots::new(&home, Some(&profile));
    assert!(!policy.allows(&alias, false));
    assert!(!policy.allows(&alias, true));
    Ok(())
}

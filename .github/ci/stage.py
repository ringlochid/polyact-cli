"""Stage read-only CI artifacts. This script has no upload or publishing path."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tarfile
import tempfile

from platforms import ROOT, packages, triple
from build_registry import CLI, MODIFICATION, PI, add, check_bwrap_sources, digest, package, runtime_files
from inspect_runtime import check_binary, compare_archive
from polyact_package.layout import validate_package_dir
from polyact_package.ripgrep import RG_MANIFEST, fetch_rg
from polyact_package.targets import PACKAGE_VARIANTS, TARGET_SPECS

OUT = ROOT / "ci-out"


def checksum(path):
    (OUT / (path.name + ".sha256")).write_text(
        f"{digest(path)}  {path.name}\n", encoding="ascii", newline="\n"
    )


def launcher(archive):
    for name in ("LICENSE", "NOTICE"):
        add(archive, name, (ROOT / name).read_bytes())
    add(archive, "README.md", (CLI / "README.md").read_bytes())
    script = (CLI / "bin/polyact.js").read_bytes()
    assert MODIFICATION.encode() in script[:256]
    add(archive, "bin/polyact.js", script, 0o755)
    for name in sorted(PI):
        add(archive, f"pi/{name}", (CLI / "pi" / name).read_bytes())
    lock = json.loads((CLI / "pi/package-lock.json").read_bytes())["packages"]
    expected = set(lock) - {""}
    for path in sorted((CLI / "pi/node_modules").rglob("*")):
        rel = path.relative_to(CLI / "pi")
        if ".bin" in rel.parts or path.name == ".package-lock.json":
            continue
        assert not path.is_symlink(), path
        if path.is_dir():
            continue
        assert path.is_file() and path.name not in {".env", "auth.json", ".npmrc"}
        name = rel.parent.as_posix()
        if path.name == "package.json" and name in expected:
            info = json.loads(path.read_bytes())
            assert info["version"] == lock[name]["version"]
            assert info["license"] == lock[name]["license"]
            assert info["license"] in {"MIT", "BSD-3-Clause", "0BSD", "Apache-2.0"}
            expected.remove(name)
        add(archive, rel.as_posix(), path.read_bytes(), 0o755 if path.stat().st_mode & 0o111 else 0o644)
    assert not expected, expected


def ripgrep(key, spec):
    if key != "linux-arm64":
        return fetch_rg(spec)
    # The upstream DotSlash entry for ARM64 selects glibc. Pin the same
    # ripgrep release for musl so search also works on Alpine.
    content = json.loads(RG_MANIFEST.read_text(encoding="utf8").split("\n", 1)[1])
    name = "ripgrep-16.0.0-aarch64-unknown-linux-musl"
    content["platforms"][spec.dotslash_platform] = {
        "hash": "sha256", "format": "tar.gz", "size": 1988157,
        "digest": "374f1886be881e8e8683d7107278f7af1b6017fda75eb97de71f5783f42b0110",
        "path": name + "/rg",
        "providers": [{"url": "https://github.com/BurntSushi/ripgrep/releases/download/16.0.0/" + name + ".tar.gz"}],
    }
    with tempfile.TemporaryDirectory() as tmp:
        manifest = Path(tmp) / "rg"
        manifest.write_text("#!/usr/bin/env dotslash\n\n" + json.dumps(content), encoding="utf8")
        return fetch_rg(spec, manifest_path=manifest)


def native(archive, key, directory):
    target = triple(key)
    spec = TARGET_SPECS[target]
    validate_package_dir(directory, PACKAGE_VARIANTS["polyact"], spec)
    expected = runtime_files(key.split("-")[0])
    if key.startswith("darwin-"):
        expected -= {"polyact-resources/bwrap", "bwrap-source.zip"}
    files = {p.relative_to(directory).as_posix() for p in directory.rglob("*") if p.is_file()}
    assert files == expected, files ^ expected
    meta = json.loads((directory / "polyact-package.json").read_bytes())
    assert meta["version"] == packages()[key]["version"]
    assert digest(directory / "polyact-path" / spec.rg_name) == digest(ripgrep(key, spec))
    if spec.is_linux:
        check_bwrap_sources((directory / "bwrap-source.zip").read_bytes())
    for name in sorted(files):
        path = directory / name
        assert path.stat().st_size and not path.is_symlink()
        if name in {"LICENSE", "NOTICE"}:
            text = path.read_bytes().replace(b"\r\n", b"\n")
            assert (ROOT / name).read_bytes().replace(b"\r\n", b"\n").strip() in text
            if name == "NOTICE":
                assert b"ripgrep" in text and b"Rust build dependencies" in text
                assert (ROOT / "NOTICE.addendum.txt").read_bytes().replace(b"\r\n", b"\n").strip() in text
                for license_file in (ROOT / "scripts/polyact_package/licenses").glob("*.txt"):
                    assert license_file.read_bytes().replace(b"\r\n", b"\n").strip() in text, license_file
            add(archive, name, text)
        executable = "/" in name
        if executable:
            check_binary(path, key)
        if executable and not spec.is_windows:
            assert os.access(path, os.X_OK)
        info = tarfile.TarInfo(f"package/vendor/{target}/{name}")
        info.size = path.stat().st_size
        info.mode = 0o755 if executable else 0o644
        with path.open("rb") as stream:
            archive.addfile(info, stream)


def filename(pkg):
    return pkg["name"][1:].replace("/", "-") + "-" + pkg["version"] + ".tgz"


def verify(folder):
    sums = []
    files = {filename(pkg): pkg for pkg in packages().values()}
    assert {path.name for path in folder.glob("*.tgz")} == files.keys()
    for name, expected in sorted(files.items()):
        path = folder / name
        line = f"{digest(path)}  {name}\n"
        assert (folder / (name + ".sha256")).read_text() == line
        with tarfile.open(path, "r|gz") as archive:
            first = archive.next()
            assert first.name == "package/package.json"
            assert json.load(archive.extractfile(first)) == expected
        sums.append(line)
    (folder / "SHA256SUMS").write_text("".join(sums), encoding="ascii", newline="\n")


def main(key):
    if key == "verify":
        return verify(OUT)
    OUT.mkdir(exist_ok=True)
    pkg = packages()[key]
    if key == "cli":
        with package(OUT, pkg) as archive:
            launcher(archive)
    else:
        target = triple(key)
        spec = TARGET_SPECS[target]
        directory = ROOT / "ci-native"
        suffix = ".zip" if spec.is_windows else ".tar.gz"
        asset = ROOT / "ci-assets" / ("polyact-" + target + suffix)
        subprocess.run([
            sys.executable, "scripts/build_polyact_package.py", "--target", target,
            "--cargo-profile", "release", "--package-dir", directory,
            "--rg-bin", ripgrep(key, spec), "--archive-output", asset,
        ], cwd=ROOT, check=True)
        compare_archive(asset, directory)
        rg = directory / "polyact-path" / spec.rg_name
        assert subprocess.check_output([rg, "--version"]).startswith(b"ripgrep 16.0.0")
        with package(OUT, pkg) as archive:
            native(archive, key, directory)
        (asset.parent / "SHA256SUMS").write_text(f"{digest(asset)}  {asset.name}\n", encoding="ascii")
    checksum(OUT / filename(pkg))


if __name__ == "__main__":
    main(sys.argv[1])

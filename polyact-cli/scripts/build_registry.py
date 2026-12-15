"""Turn verified offline archives into npm packages without publishing (Python 3.11+)."""

import argparse
import gzip
import hashlib
import io
import json
import tarfile
import tempfile
import zipfile
from contextlib import contextmanager
from pathlib import Path, PurePosixPath

CLI = Path(__file__).resolve().parents[1]
TARGETS = {"win32": "x86_64-pc-windows-msvc", "linux": "x86_64-unknown-linux-gnu"}
# Digests of the binaries extracted from scripts/polyact_package/rg (16.0.0).
RG = {
    "win32": "a140ac0ec5346e6aa59e13bdb09f001237632bafcede54c13b885e08efcecf64",
    "linux": "a60f4ad2206cb0234c077d9789231fd8a0f9895ff2e2dbbb3d2c944dc14b2613",
}
MODIFICATION = "Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4."
PI = {"bridge.mjs", "catalog.mjs", "adapter.mjs", "cli.mjs", "NOTICE"}


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def manifests():
    source = json.loads((CLI / "package.json").read_bytes())
    pi = json.loads((CLI / "pi/package.json").read_bytes())
    base = {key: source[key] for key in ("license", "version")}
    version = source["version"]
    base.update(polyactModification=MODIFICATION, engines=pi["engines"], cpu=["x64"])
    packages = {
        os: dict(
            base,
            name=f"@polyact/cli-{os}-x64",
            os=[os],
            description=f"Native PolyAct runtime for {os} x64",
        )
        for os in TARGETS
    }
    packages["linux"]["libc"] = ["glibc"]
    packages["cli"] = dict(
        base,
        name=source["name"],
        repository=source["repository"],
        description=source["description"],
        type="module",
        bin=source["bin"],
        os=list(TARGETS),
        dependencies=pi["dependencies"],
        bundleDependencies=list(pi["dependencies"]),
        optionalDependencies={pkg["name"]: version for pkg in packages.values()},
    )
    return packages


def add(archive, name, data, mode=0o644):
    item = tarfile.TarInfo("package/" + name)
    item.size = len(data)
    item.mode = mode
    archive.addfile(item, io.BytesIO(data))


@contextmanager
def package(folder, manifest):
    filename = (
        manifest["name"][1:].replace("/", "-") + "-" + manifest["version"] + ".tgz"
    )
    with (
        (folder / filename).open("wb") as raw,
        gzip.GzipFile("", "wb", compresslevel=6, fileobj=raw, mtime=0) as zipped,
        tarfile.open(mode="w|", fileobj=zipped) as out,
    ):
        add(out, "package.json", (json.dumps(manifest, indent=2) + "\n").encode())
        yield out


def runtime_files(os):
    ext = ".exe" if os == "win32" else ""
    files = {
        "bin/" + n + ext
        for n in ("polyact", "polyact-exec-server", "polyact-code-mode-host")
    }
    files.add("polyact-path/rg" + ext)
    if os == "win32":
        files.update(
            {
                "polyact-resources/polyact-command-runner.exe",
                "polyact-resources/polyact-windows-sandbox-setup.exe",
            }
        )
    else:
        files.update({"polyact-resources/bwrap", "bwrap-source.zip"})
    return files | {"polyact-package.json", "NOTICE", "LICENSE"}


def check_bwrap_sources(data):
    # Reject stale offline artifacts. Never rewrite sources after building the binary.
    with zipfile.ZipFile(io.BytesIO(data)) as source:
        paths = source.namelist()
        for name in ("bwrap/Cargo.toml", "bwrap/build.rs", "bwrap/src/main.rs", "bwrap/config.h"):
            expected = (CLI.parent / "polyact-rs" / name).read_bytes()
            if paths.count(name) != 1 or MODIFICATION.encode() not in expected[:256]:
                raise ValueError(f"Missing bwrap source or modification notice: {name}")
            if source.read(name).replace(b"\r\n", b"\n") != expected.replace(b"\r\n", b"\n"):
                raise ValueError(f"Stale bwrap source: {name}")


def split(path, os, version, native, entry):
    target = TARGETS[os]
    vendor = "package/vendor/" + target + "/"
    remaining = runtime_files(os)
    lock = json.loads((CLI / "pi/package-lock.json").read_bytes())["packages"]
    expected = set(lock) - {""}
    seen = set()
    pi_files = set()
    with tarfile.open(path, "r|gz") as archive:
        for item in archive:
            name = item.name
            if (
                not item.isfile()
                or name in seen
                or "\\" in name
                or ".." in PurePosixPath(name).parts
                or not name.startswith("package/")
            ):
                raise ValueError(f"Unsafe archive entry: {name}")
            seen.add(name)
            src = archive.extractfile(item)
            if name.startswith(vendor):
                rel = name[len(vendor) :]
                if rel not in remaining or not item.size:
                    raise ValueError(f"Invalid runtime file: {name}")
                remaining.remove(rel)
                if rel.startswith(("bin/", "polyact-resources/")):
                    # Preserve Unix modes even on a Windows build host.
                    if os == "linux" and not item.mode & 0o111:
                        raise ValueError(f"Not executable: {name}")
                    native.addfile(item, src)
                    continue
                data = src.read()
                if rel == "bwrap-source.zip":
                    check_bwrap_sources(data)
                if rel == "NOTICE":
                    notice = (CLI.parent / "NOTICE").read_bytes().replace(b"\r\n", b"\n")
                    if notice.strip() not in data.replace(b"\r\n", b"\n"):
                        raise ValueError("Stale native notice")
                if rel == "polyact-package.json":
                    meta = json.loads(data)
                    if (
                        meta["target"],
                        meta["version"],
                        meta["variant"],
                        meta["pathDir"],
                    ) != (target, version, "polyact", "polyact-path"):
                        raise ValueError(f"Wrong runtime: {meta}")
                if (
                    rel.startswith("polyact-path/")
                    and hashlib.sha256(data).hexdigest() != RG[os]
                ):
                    raise ValueError("Unexpected ripgrep binary")
                if rel in ("LICENSE", "NOTICE"):
                    if rel == "NOTICE" and b"ripgrep" not in data:
                        raise ValueError("Missing ripgrep notice")
                    add(native, rel, data)
                add(native, name[8:], data, item.mode)
            elif name.startswith("package/pi/"):
                rel = name[len("package/pi/") :]
                if rel not in PI or src.read().replace(b"\r\n", b"\n") != (
                    CLI / "pi" / rel
                ).read_bytes().replace(b"\r\n", b"\n"):
                    raise ValueError(f"Unexpected Pi source: {name}")
                pi_files.add(rel)
            elif name.startswith("package/node_modules/"):
                rel = name[8:]
                if PurePosixPath(rel).name.lower() in {".npmrc", ".env", "auth.json"}:
                    raise ValueError(f"Sensitive file: {name}")
                if rel.endswith("/package.json") and rel[:-13] in expected:
                    module = rel[:-13]
                    data = src.read()
                    info = json.loads(data)
                    if (
                        info["version"] != lock[module]["version"]
                        or info["license"] != lock[module]["license"]
                        or info["license"]
                        not in {"MIT", "BSD-3-Clause", "0BSD", "Apache-2.0"}
                    ):
                        raise ValueError(f"Review dependency: {name}")
                    expected.remove(module)
                    if entry:
                        add(entry, rel, data)
                elif entry:
                    entry.addfile(item, src)
    if remaining or expected or pi_files != PI:
        raise ValueError(f"Incomplete release: {remaining}, {expected}, {pi_files}")


def build(release):
    packages = manifests()
    version = packages["cli"]["version"]
    sums = {
        name: sha
        for sha, name in (
            line.split() for line in (release / "SHA256SUMS").read_text().splitlines()
        )
    }
    destination = release / "npm"
    with tempfile.TemporaryDirectory(dir=release) as tmp:
        folder = Path(tmp)
        with package(folder, packages["cli"]) as entry:
            for filename in ("LICENSE", "NOTICE"):
                add(entry, filename, (CLI.parent / filename).read_bytes())
            add(entry, "README.md", (CLI / "README.md").read_bytes())
            launcher = (CLI / "bin/polyact.js").read_bytes().replace(b"\r\n", b"\n")
            if MODIFICATION.encode() not in launcher[:256]:
                raise ValueError("Missing launcher modification notice")
            add(entry, "bin/polyact.js", launcher, 0o755)
            for filename in sorted(PI):
                add(entry, "pi/" + filename, (CLI / "pi" / filename).read_bytes())
            for os, target in TARGETS.items():
                path = release / f"polyact-{version}-{target}-pi.tgz"
                if digest(path) != sums[path.name]:
                    raise ValueError(f"Checksum mismatch: {path}")
                with package(folder, packages[os]) as native:
                    add(
                        native,
                        "README.md",
                        b"Native support package. Install @polyact/cli instead.\n",
                    )
                    # Bundle the tested JS dependencies once in the common launcher.
                    split(path, os, version, native, entry if os == "linux" else None)
        files = sorted(folder.glob("*.tgz"))
        checksums = "".join(f"{digest(p)}  {p.name}\n" for p in files)
        (folder / "SHA256SUMS").write_text(checksums, encoding="ascii", newline="\n")
        destination.mkdir(exist_ok=True)
        for file in [*files, folder / "SHA256SUMS"]:
            file.replace(destination / file.name)
        print(destination, checksums, sep="\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "release", type=Path, help="Release directory with SHA256SUMS and Pi archives"
    )
    build(parser.parse_args().release)

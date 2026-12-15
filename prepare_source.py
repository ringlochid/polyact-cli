"""Restore annotated build inputs locally, with no downloads and no overwrites."""
import argparse
import base64
import hashlib
from pathlib import Path
import stat

EXPECTED = 114
ROOT = Path(__file__).resolve().parent
NOTICE = b"Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4."
STORE = ROOT / "source-inputs"


def require(ok, path):
    if not ok:
        raise SystemExit(f"Unexpected input or existing local changes at {path}")


def regular(path, mode):
    info = path.lstat()
    require(mode(info.st_mode) and not getattr(info, "st_file_attributes", 0) &
            getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 1024), path)


def inputs():
    regular(STORE, stat.S_ISDIR)
    manifest = STORE / "manifest.tsv"
    regular(manifest, stat.S_ISREG)
    lines = manifest.read_text(encoding="utf-8").splitlines()
    require(len(lines) == EXPECTED + 1, manifest)
    seen = set()
    for line in lines[1:]:
        name, digest, encoding = line.split("\t")
        parts = name.split("/")
        require(len(parts) >= 1 and all(p not in ("", ".", "..", ".git", "source-inputs")
                and all(c.isascii() and (c.isalnum() or c in "-_.@") for c in p)
                for p in parts), name)
        target = ROOT.joinpath(*parts)
        require(target not in seen, target)
        seen.add(target)
        for parent in reversed(target.relative_to(ROOT).parents):
            parent = ROOT / parent
            if parent == ROOT:
                continue
            try:
                regular(parent, stat.S_ISDIR)
            except FileNotFoundError:
                break
        source = STORE / (hashlib.sha256(name.encode()).hexdigest()[:24] + ".source")
        regular(source, stat.S_ISREG)
        header = NOTICE + b"\nBuild input: " + name.encode() + b"\nEncoding: " + encoding.encode() + b"\n\n"
        raw = source.read_bytes()
        require(raw.startswith(header), source)
        data = raw[len(header):]
        if encoding == "base64":
            data = base64.b64decode(data.rstrip(b"\n"), validate=True)
        else:
            require(encoding == "utf-8", source)
        require(hashlib.sha256(data).hexdigest() == digest, source)
        try:
            regular(target, stat.S_ISREG)
        except FileNotFoundError:
            yield target, data
        else:
            require(target.read_bytes() == data, target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Verify all restored inputs without writing")
    args = parser.parse_args()
    missing = list(inputs())
    if args.check and missing:
        raise SystemExit(f"Run prepare_source.py first. Missing {len(missing)} files.")
    for target, data in missing:
        target.parent.mkdir(exist_ok=True, parents=True)
        with target.open("xb") as output:
            output.write(data)
    print(f"Verified {EXPECTED} annotated inputs. Restored {len(missing)} files.")


if __name__ == "__main__":
    main()



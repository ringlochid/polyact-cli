"""Inspect executable formats and compare portable archive bytes to the staging tree."""
import hashlib
import struct
import tarfile
import zipfile

from build_registry import digest


def check_binary(path, key):
    system, arch = key.split("-")
    arm = arch == "arm64"
    with path.open("rb") as f:
        h = f.read(64)
        if system == "linux":
            assert h.startswith(b"\x7fELF\x02\x01"), path
            assert struct.unpack_from("<H", h, 18)[0] == (183 if arm else 62), path
            offset = struct.unpack_from("<Q", h, 32)[0]
            size, count = struct.unpack_from("<HH", h, 54)
            assert size == 56 and 0 < count < 1024, path
            f.seek(offset)
            for _ in range(count):
                # A portable musl executable must not require a host ELF loader.
                assert struct.unpack_from("<I", f.read(size))[0] != 3, path
        elif system == "win32":
            assert h.startswith(b"MZ"), path
            f.seek(struct.unpack_from("<I", h, 60)[0])
            assert f.read(4) == b"PE\0\0", path
            assert struct.unpack("<H", f.read(2))[0] == (0xAA64 if arm else 0x8664), path
        else:
            assert system == "darwin"
            assert struct.unpack_from("<II", h) == (0xFEEDFACF, 0x100000C if arm else 0x1000007), path


def compare_archive(asset, directory):
    expected = {p.relative_to(directory).as_posix(): digest(p)
                for p in directory.rglob("*") if p.is_file()}

    def compare(name, stream):
        with stream:
            assert hashlib.file_digest(stream, "sha256").hexdigest() == expected.pop(name), name

    if asset.suffix == ".zip":
        with zipfile.ZipFile(asset) as z:
            for item in z.infolist():
                if not item.is_dir():
                    compare(item.filename, z.open(item))
    else:
        with tarfile.open(asset, "r|gz") as archive:
            for item in archive:
                if not item.isdir():
                    assert item.isfile(), item.name
                    if "/" in item.name:
                        assert item.mode & 0o111, item.name
                    compare(item.name, archive.extractfile(item))
    assert not expected, list(expected)

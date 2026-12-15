"""Publish verified cache entries without exposing partial downloads to readers."""

import stat
import tempfile
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path


def same_contents(candidate: Path, dest: Path) -> bool:
    if dest.is_symlink() or not dest.is_file():
        return False
    source, installed = candidate.stat(), dest.stat()
    if source.st_size != installed.st_size or (
        source.st_mode & stat.S_IXUSR and not installed.st_mode & stat.S_IXUSR
    ):
        return False
    with candidate.open("rb") as left, dest.open("rb") as right:
        while chunk := left.read(1024 * 1024):
            if right.read(len(chunk)) != chunk:
                return False
        return not right.read(1)


@contextmanager
def cache_candidate(dest: Path) -> Iterator[Path]:
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".fetch-", dir=dest.parent) as tmp:
        candidate = Path(tmp) / dest.name
        yield candidate
        # Another builder may have populated this entry while we were fetching.
        if not same_contents(candidate, dest):
            try:
                candidate.replace(dest)
            except PermissionError:
                # On Windows an open reader can prevent a concurrent replacement.
                if not same_contents(candidate, dest):
                    raise

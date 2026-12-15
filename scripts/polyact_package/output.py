"""Validate destinations before replacing existing PolyAct build outputs."""

import os
import stat
import sys
from collections.abc import Iterable, Sequence
from pathlib import Path


def checked_output_path(path: Path) -> Path:
    # Resolve only after checking the caller's path, including dangling links
    # and Windows directory junctions. Reject traversal through a linked parent.
    absolute = path.absolute()
    for part in (*reversed(absolute.parents), absolute):
        try:
            info = part.lstat()
        except FileNotFoundError:
            continue
        if stat.S_ISLNK(info.st_mode) or (
            getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
        ):
            # macOS exposes its standard temporary roots via these aliases.
            if part == absolute:
                raise RuntimeError(f"Refusing to replace a linked output: {part}")
            if sys.platform == "darwin" and part in (Path("/tmp"), Path("/var")):
                if part.resolve() == Path("/private") / part.name:
                    continue
            if (
                sys.platform == "linux"
                and part == Path("/var/run")
                and part.resolve() == Path("/run")
            ):
                continue
            raise RuntimeError(f"Refusing to replace output through a link: {part}")
    return absolute.resolve()


def protect_inputs(outputs: Sequence[Path], inputs: Iterable[Path]) -> None:
    # The caller may supply a symlink stored in the directory being replaced,
    # or a link elsewhere whose target is inside that directory. Protect both.
    for source in inputs:
        for path in (Path(os.path.abspath(source)), source.resolve()):
            for output in outputs:
                if path.is_relative_to(output) or (
                    output.exists() and path.exists() and output.samefile(path)
                ):
                    raise RuntimeError(f"Output {output} overlaps input {source}")

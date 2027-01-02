"""Make a sibling Windows ZIP from an already checked full package.

Keep the application and dependency notices. Only the two lookup
atlases are optional. No reads from an installed copy or the user's profile.
"""
import argparse
import re
from hashlib import file_digest
from pathlib import Path
from shutil import copyfileobj
from zipfile import ZIP_DEFLATED, ZipFile


def sibling(full):
    return full.with_name(full.stem + "-lite.zip")


def _members(z):
    names = z.namelist()
    if len(set(n.casefold() for n in names)) != len(names):
        raise ValueError("Duplicate Windows path")
    result = []
    for n in names:
        if ":" in n or "\\" in n or any(p in ("", ".", "..") for p in n.split("/")):
            raise ValueError("Invalid member path")
        if n.startswith("knowledge/"):
            if not n.endswith((".irsa", ".irsl")):
                raise ValueError("Unexpected atlas file")
            continue
        if re.fullmatch(r"(?:guides/)?(?:PEN-RESULTS|CSP-COMPARISON|SHORTCUTS)(?:\.(?:zh-CN|ja|ko|en))?\.md", n):
            result.append(n)
            continue
        if re.fullmatch(r"readme-assets/(?:zh-TW|ja|zh-CN|ko|en)-(?:motions|illustration|pose|comic|blank)\.png", n):
            result.append(n)
            continue
        if n not in ("Irism.exe", "SHA256.txt", "LICENSE.md",
                     "irism_thumbnail.dll","Enable-IRSP.cmd","Disable-IRSP.cmd",
                     "README.md", "README.en.md", "README.ja.md", "README.ko.md",
                     "README.zh-CN.md") and not n.startswith("notices/"):
            raise ValueError(f"Unexpected distribution member {n}")
        if n.lower().endswith((".irsa", ".irsl")):
            raise ValueError("Atlas file outside knowledge/")
        result.append(n)
    if len(names) == len(result) or not {"Irism.exe", "SHA256.txt", "LICENSE.md"} <= set(result):
        raise ValueError("Expected full Windows package")
    if not any(n.startswith("notices/") for n in result):
        raise ValueError("Missing notices")
    return result


def _digest(path):
    with path.open("rb") as f:
        return file_digest(f, "sha256").hexdigest()


def _check(full, lite):
    with ZipFile(full) as source, ZipFile(lite) as target:
        names = _members(source)
        if target.namelist() != names:
            raise ValueError("Lite file list mismatch")
        for name in names:
            with source.open(name) as a, target.open(name) as b:
                if file_digest(a, "sha256").digest() != file_digest(b, "sha256").digest():
                    raise ValueError(f"Lite member mismatch {name}")


def verify(full):
    lite = sibling(full)
    _check(full, lite)
    if lite.with_suffix(".zip.sha256").read_text("ascii").strip() != f"{_digest(lite)}  {lite.name}":
        raise ValueError("Lite checksum mismatch")
    return lite


def build(full):
    lite = sibling(full)
    part = lite.with_suffix(".zip.part")
    checksum = lite.with_suffix(".zip.sha256")
    if lite.exists() or checksum.exists():
        return verify(full)
    with ZipFile(full) as source:
        names = _members(source)
        with ZipFile(part, "x", compression=ZIP_DEFLATED, compresslevel=1) as target:
            for name in names:
                with source.open(name) as a, target.open(name, "w") as b:
                    copyfileobj(a, b, length=1024 * 1024)
    _check(full, part)
    total = _digest(part)
    part.rename(lite)
    with checksum.open("x", encoding="ascii", newline="\n") as stream:
        stream.write(f"{total}  {lite.name}\n")
    print("Lite verified", lite, lite.stat().st_size, total, flush=True)
    return lite


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("full", type=Path)
    build(parser.parse_args().full)

"""Local housekeeping for a verified immutable Irism Windows release.

The publisher is the only entry point. No polling, Git writes, or GitHub writes.
"""
from contextlib import ExitStack, contextmanager
from hashlib import file_digest
from pathlib import Path
from zipfile import BadZipFile, ZipFile
import json
import os
import re
import shutil
import stat
import time
import urllib.request

REPO = "cuffuuguu/Irism"
API = f"https://api.github.com/repos/{REPO}"
RC = re.compile(r"Irism-(\d+\.\d+\.\d+)-rc\d+(?:\.\d+)?-win-x64(?:-lite)?\.zip", re.ASCII)
CARGO_DIRS = {"build", "deps", "incremental", "examples", ".fingerprint"}
# Strictly limited to generated Cargo subtrees. Keep packages and user assets
# outside these subtrees, even under target/, completely out of scope.
CARGO_EXT = set(".d .exe .dll .pdb .lib .a .rlib .rmeta .o .obj .bin .lock .json .timestamp "
                ".exp .expr .res .rc .ico .pc .h .rs .def .so .dylib".split()) | {""}


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def digest(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def safe(path, root):
    """Reject a link or junction anywhere along the path, including dangling links."""
    require(path != root and path.is_relative_to(root) and ".." not in path.parts, "Path outside workspace")
    current = root
    for component in path.relative_to(root).parts:
        current /= component
        try:
            info = current.lstat()
        except FileNotFoundError:
            break
        require(not stat.S_ISLNK(info.st_mode) and not (getattr(info, "st_file_attributes", 0)
                & stat.FILE_ATTRIBUTE_REPARSE_POINT), f"Linked path: {current}")
    require(path.resolve() == path, f"Unexpected resolved path: {path}")
    return path


def receipt(root, version):
    require(re.fullmatch(r"\d+\.\d+\.\d+", version, re.ASCII), "Expected a stable version")
    return safe(root / "dist" / f".cleanup-v{version}.pending", root)


def arm(folder, version):
    # This records no paths. A prior release check can never pick up a later build.
    folder = folder.absolute()
    root = folder.parent.parent.resolve()
    pending = receipt(root, version)
    require(safe(folder, root) == root / "dist" / f"github-v{version}", "Wrong release directory")
    with pending.open("x", encoding="ascii") as out:
        json.dump({"checksums": digest(folder / "SHA256SUMS.txt"), "cutoff_ns": time.time_ns()}, out)


def metadata(path):
    request = urllib.request.Request(API + path, headers={"User-Agent": "Irism-release-verification"})
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def verify_public(release, root, version, checksum):
    """Use fresh public data and immutable asset URLs, never URLs supplied by a local JSON file."""
    tag = "v" + version
    latest = metadata("/releases/latest")
    require(latest.get("id") and latest["id"] == release.get("id") and latest["tag_name"] == tag
            and latest.get("draft") is False and latest.get("prerelease") is False
            and latest.get("immutable") is True and latest["author"].get("id") == 119902881
            and latest["author"].get("login", "").lower() == "cuffuuguu"
            and latest["html_url"] == f"https://github.com/{REPO}/releases/tag/{tag}"
            and latest["body"].replace("\r\n", "\n").strip() == release["body"].replace("\r\n", "\n").strip(),
            "Public release does not match this build")
    ref = metadata("/git/ref/tags/" + tag)["object"]
    if ref["type"] == "tag":
        ref = metadata("/git/tags/" + ref["sha"])["object"]
    require(ref["type"] == "commit" and re.fullmatch("[a-f0-9]{40}", ref["sha"]), "Invalid release tag")
    target = latest["target_commitish"]
    if target == "main":
        target = metadata("/git/ref/heads/main")["object"]["sha"]
    require(ref["sha"] == target, "Unexpected tag commit")
    folder = safe(root / "dist" / f"github-{tag}", root)
    expected = {f"Irism-{version}-win-x64-lite.zip", f"Irism-{version}-win-x64-data1.exe"}
    sums = safe(folder / "SHA256SUMS.txt", root)
    require(digest(sums) == checksum, "Local release checksums changed")
    hashes = {name: code for code, name in
              (line.split("  ", 1) for line in sums.read_text("ascii").splitlines())}
    require(set(hashes) == expected, "Unexpected stable release file list")
    hashes[sums.name] = checksum
    assets = latest["assets"]
    require(len(assets) == len(hashes) and {a["name"] for a in assets} == set(hashes),
            "Missing or unexpected assets")
    for asset in assets:
        name = asset["name"]
        local = safe(folder / name, root)
        url = f"https://github.com/{REPO}/releases/download/{tag}/{name}"
        size = local.stat().st_size
        require(asset["state"] == "uploaded" and asset["size"] == size > 0
                and asset["digest"] == "sha256:" + hashes[name]
                and asset["browser_download_url"] == url and digest(local) == hashes[name],
                f"Asset mismatch: {name}")
        with urllib.request.urlopen(url, timeout=120) as response:
            require(response.status == 200 and file_digest(response, "sha256").hexdigest() == hashes[name],
                    f"Public download mismatch: {name}")
    return ref["sha"]


def checked_tree(path, cutoff):
    """Return only ordinary, unchanged files and directories, children first."""
    with os.scandir(path) as entries:
        for entry in entries:
            # Windows DirEntry.stat() does not populate the file index. Use
            # lstat for both observations so replacement detection still works.
            child = Path(entry.path)
            info = child.lstat()
            require(not (getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)
                    and not stat.S_ISLNK(info.st_mode) and info.st_mtime_ns <= cutoff,
                    f"Link or newer entry: {entry.name}")
            if stat.S_ISDIR(info.st_mode):
                require(entry.name not in {".git", "src", "docs"},
                        "Source directory detected")
                yield from checked_tree(child, cutoff)
            else:
                require(stat.S_ISREG(info.st_mode), "Unexpected file type")
            yield child, info


def unchanged(path, info):
    now = path.lstat()
    require((now.st_size, now.st_mtime_ns, now.st_ino, now.st_mode) ==
            (info.st_size, info.st_mtime_ns, info.st_ino, info.st_mode), "Changed since scan")


def remove_tree(path, root, entries):
    # Never recursively delete an unexamined directory. A new file prevents rmdir.
    safe(path, root)
    parent = path
    for child, info in entries:
        if child.parent != parent:
            parent = safe(child.parent, root)
        if stat.S_ISDIR(info.st_mode):
            child.rmdir()
        else:
            unchanged(child, info)
            child.unlink()
    path.rmdir()


def registered_app():
    if os.name != "nt":
        return None
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_CLASSES_ROOT, r"Irism.Drawing\shell\open\command") as key:
            return winreg.QueryValueEx(key, None)[0].casefold()
    except FileNotFoundError:
        return None


def clean_rc(archive, root, cutoff, registered, allowed):
    folder = safe(archive.with_suffix(""), root)
    require(not registered or str(folder).casefold() not in registered, "Registered application")
    checksum = safe(archive.with_suffix(".zip.sha256"), root)
    for path in (safe(archive, root), checksum):
        require(path.is_file() and path.stat().st_mtime_ns <= cutoff, "Missing or newer artifact")
    original, sidecar = archive.lstat(), checksum.lstat()
    require(checksum.stat().st_size < 256 and checksum.read_text("ascii").strip() ==
            f"{digest(archive)}  {archive.name}", "Unverified RC archive")
    with ZipFile(archive) as z:
        names = set(z.namelist())
        require(len(names) == len(z.infolist()) and {"Irism.exe", "SHA256.txt", "notices/dependencies.txt"} <= names
                and all(name in allowed or re.fullmatch(r"knowledge/(?:pose|light)-[0-9]{2}\.irs[al]", name)
                        for name in names)
                and z.getinfo("SHA256.txt").file_size < 256, "Unrecognized RC package")
        with z.open("Irism.exe") as exe:
            code = file_digest(exe, "sha256").hexdigest()
        require(z.read("SHA256.txt").decode("ascii").strip().lower() == f"{code}  irism.exe",
                "Unverified RC executable")
        if folder.exists():
            entries = list(checked_tree(folder, cutoff))
            files = {p.relative_to(folder).as_posix(): p for p, s in entries if stat.S_ISREG(s.st_mode)}
            require(files.keys() == names, "Extra or missing files in unpacked candidate")
            # A running EXE/DLL on Windows is not writable. Check before touching any of its assets.
            for name, path in files.items():
                if os.name == "nt" and path.suffix.lower() in {".exe", ".dll"} and "/" not in name:
                    with path.open("r+b"):
                        pass
                require(path.stat().st_size == z.getinfo(name).file_size, "RC file changed")
                with z.open(name) as stored:
                    require(file_digest(stored, "sha256").hexdigest() == digest(path), "RC file changed")
            unchanged(archive, original)
            unchanged(checksum, sidecar)
            remove_tree(folder, root, entries)
    unchanged(safe(archive, root), original)
    unchanged(safe(checksum, root), sidecar)
    archive.unlink()
    checksum.unlink()


@contextmanager
def cargo_idle(directory, root):
    with ExitStack() as locks:
        for name in (".cargo-lock", ".cargo-artifact-lock", ".cargo-build-lock"):
            path = safe(directory / name, root)
            if not path.exists() and name != ".cargo-lock":
                continue
            stream = locks.enter_context(path.open("r+b"))
            if os.name == "nt":
                import msvcrt
                msvcrt.locking(stream.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def cargo_folders(root):
    target = safe(root / "target", root)
    yield target
    yield target / "irism-r4-ci"
    lanes = safe(target / "lanes", root)
    if lanes.is_dir():
        for lane in lanes.iterdir():
            if re.fullmatch("[a-z0-9_-]+", lane.name):
                yield lane / "target"


def clean(root, version, cutoff):
    skipped = []
    before = shutil.disk_usage(root).free
    limit = tuple(map(int, version.split(".")))
    registered = registered_app()
    stable = root / "dist" / f"github-v{version}" / f"Irism-{version}-win-x64-lite.zip"
    with ZipFile(safe(stable, root)) as archive:
        allowed = set(archive.namelist())
    for path in (root / "dist").glob("Irism-*-rc*-win-x64*.zip"):
        match = RC.fullmatch(path.name)
        if not match or tuple(map(int, match[1].split("."))) > limit:
            continue
        try:
            clean_rc(path, root, cutoff, registered, allowed)
            print("Removed verified candidate", path.name)
        except (ValueError, OSError, BadZipFile, RuntimeError) as error:
            skipped.append((path, str(error)))
    for target in cargo_folders(root):
        for profile in ("debug", "release"):
            folder = target / profile
            try:
                if not safe(folder, root).is_dir():
                    continue
                require(safe(target / "CACHEDIR.TAG", root).read_bytes().startswith(
                    b"Signature: 8a477f597d28d172789f06886806bc55"), "Not a Cargo cache")
                with cargo_idle(folder, root):
                    for name in sorted(CARGO_DIRS):
                        path = safe(folder / name, root)
                        if not path.is_dir():
                            continue
                        entries = list(checked_tree(path, cutoff))
                        require(all(p.suffix.lower() in CARGO_EXT for p, s in entries if stat.S_ISREG(s.st_mode)),
                                "Unexpected cache content")
                        remove_tree(path, root, entries)
                        print("Removed build cache", path.relative_to(root))
            except (OSError, ValueError) as error:
                skipped.append((folder, str(error)))
    for path, reason in skipped:
        print("Kept", path.relative_to(root), reason)
    print(f"Post-release cleanup: {(shutil.disk_usage(root).free-before)/2**30:.2f} GiB net space freed")
    return skipped


def after_publication(release, root, version):
    """Only a new local package can arm a cleanup. Read-only checks remain safe for older versions."""
    if release.get("draft") is not False or release.get("prerelease") is not False:
        return
    pending = receipt(root, version)
    if not pending.is_file():
        return
    data = json.loads(pending.read_text("ascii"))
    cutoff = data["cutoff_ns"]
    require(0 < cutoff <= time.time_ns(), "Invalid package timestamp")
    commit = verify_public(release, root, version, data["checksums"])
    # An exclusive receipt prevents concurrent or repeated public checks from deleting new work.
    done = pending.with_suffix(".verified")
    with done.open("x", encoding="ascii") as f:
        json.dump({"commit": commit, "release": release["id"], "cutoff_ns": cutoff}, f)
    pending.unlink()
    clean(root, version, cutoff)

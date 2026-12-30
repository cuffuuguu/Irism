"""Run stage to validate offline assets, then finish after testing Irism.exe.

Use the previous Windows distribution as the allowlist. Never collect local
artwork or personal files from the developer's working tree.
"""
import argparse
from hashlib import file_digest, sha256
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZIP_STORED, ZipFile

ROOT = Path("dist/Irism")
VERSION=(Path("windows") / "VERSION").read_text(encoding="ascii").strip()
OUTPUT = Path(f"dist/Irism-{VERSION}-r3-win-x64.zip")
PART = OUTPUT.with_suffix(".zip.part")
FOLDERS = ("knowledge", "pose", "notices")



def digest(stream):
    return file_digest(stream, "sha256").hexdigest().upper()


def hash_file(path):
    with path.open("rb") as fp:
        return digest(fp)


def approved_assets():
    prefixes = tuple(folder + "/" for folder in FOLDERS)
    with ZipFile("dist/Irism-win-x64.zip") as previous:
        names = {n for n in previous.namelist() if n.startswith(prefixes) and not n.endswith("/")}
    names.add("pose/photo.py")
    for model in ("person_detection_mediapipe", "pose_estimation_mediapipe"):
        names.update({f"pose/{model}/LICENSE", f"pose/{model}/{model}_2023mar.onnx"})
    required = {"pose/" + p for p in (
        "runtime/python.exe", "predict.py", "model.safetensors", "motion.safetensors",
        "language.safetensors", "tokenizer.json", "MODEL-NOTICES.md",
    )}
    if not required <= names or sum(n.startswith("knowledge/") for n in names) != 26:
        raise RuntimeError("Missing model, runtime, or knowledge pages")
    return names


def stage():
    approved = approved_assets()
    names = {path.relative_to(ROOT).as_posix() for folder in FOLDERS
             for path in (ROOT / folder).rglob("*") if path.is_file()}
    if names != approved:
        raise RuntimeError(sorted(names ^ approved)[:15])
    # Resume completed entries after an interruption. Some runtime libraries
    # predate the minimum ZIP timestamp. Clamp only their archive metadata.
    with ZipFile(PART, "a" if PART.exists() else "x", strict_timestamps=False) as z:
        done = set(z.namelist())
        if not done <= approved or len(done) != len(z.infolist()):
            raise RuntimeError("Unexpected entries in staged archive")
        for name in sorted(names - done):
            method = ZIP_STORED if name.startswith("knowledge/") else ZIP_DEFLATED
            z.write(ROOT / name, name, compress_type=method, compresslevel=1)
    with ZipFile(PART) as z:
        for name in names:
            with z.open(name) as stream:
                if digest(stream) != hash_file(ROOT / name):
                    raise RuntimeError(name)
    print("Validated", len(names), "files.", flush=True)


def finish():
    if not PART.is_file() or OUTPUT.exists():
        raise SystemExit("Stage the resources first and use a new output filename")
    files = [Path("target/release/Irism.exe"), Path("tools/Import-CSP.cmd"), Path("LICENSE.md")]
    files += [Path('README'+lang+'.md') for lang in ('', '.en', '.ja', '.ko', '.zh-CN')]
    expected = {f.name: hash_file(f) for f in files}
    checksum = (expected["Irism.exe"] + "  Irism.exe\n").encode("ascii")
    with ZipFile(PART, "a", compression=ZIP_DEFLATED, compresslevel=4, strict_timestamps=False) as z:
        if set(z.namelist()) != approved_assets() or len(z.namelist()) != len(set(z.namelist())):
            raise RuntimeError("Incomplete or duplicate offline assets")
        for f in files:
            z.write(f, f.name)
        z.writestr("SHA256.txt", checksum)
    with ZipFile(PART) as z:
        if z.read("SHA256.txt") != checksum:
            raise RuntimeError("Binary checksum missing")
        for name, value in expected.items():
            if sha256(z.read(name)).hexdigest().upper() != value:
                raise RuntimeError(name)
        if bad := z.testzip():
            raise RuntimeError(f"CRC mismatch for {bad}")
        print("Final", len(z.namelist()), "entries", flush=True)
    value = hash_file(PART)
    PART.rename(OUTPUT)
    OUTPUT.with_suffix(".zip.sha256").write_text(f"{value}  {OUTPUT.name}\n", encoding="ascii")
    print(OUTPUT, OUTPUT.stat().st_size, value, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("stage", "finish"))
    {"stage": stage, "finish": finish}[parser.parse_args().action]()

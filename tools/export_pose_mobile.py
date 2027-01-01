"""Stage portable text-to-pose weights from the verified Windows release.

Usage: python -B tools/export_pose_mobile.py [--verify-only] [--fixtures]
No downloads, conversion, quantization, user prompts or model training. The
default export uses only the standard library. Optional reference inference
uses the locally installed Irism Windows CPU interpreter in isolated mode.
"""
from hashlib import file_digest, sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile
import argparse
import json
import math
import os
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
NAME = "Irism-0.1.3-win-x64-lite"
RELEASE = ROOT / "dist/github-v0.1.3" / (NAME + ".zip")
SOURCE = ROOT / "dist" / NAME
OUTPUT = ROOT / "target/pose-mobile/pose"
ARCHIVE_SHA256 = "52c1a7e9f4ad9f47cf7a8996348b46fd2768f784a5804f2bdd4193fccd14f087"
# Exact digests from the immutable release, including the attributed adapter.
HASHES = {
    "model.safetensors": "eaa086f0ffee582aeb45b36e34cdd1fe2d6de2bef61f8a559a1bbc9bd955917b",
    "tokenizer.json": "2c3387be76557bd40970cec13153b3bbf80407865484b209e655e5e4729076b8",
    "language.safetensors": "ffd8353cf69d8917223060d6abac348d2f9c45c0a60ac88262c3552f53e232d3",
    "motion.safetensors": "fc8aed88bd134758a8c6a3561cbb6d51e003662792e57ae5e3a77248781b96f7",
    "README.md": "1e98ea05b0de579fcaad3d625b62ea55647142ed674d5f5ebf1440e4bbbb6f23",
    "LICENSE-APACHE": "a60eea817514531668d7e00765731449fe14d059d3249e0bc93b36de45f759f2",
    "MODEL-NOTICES.md": "f634ac78a9158e884d3dddddb5ac8bc169d92a24f4aa136555a85a5a1c6d51b0",
    "LICENSE.md": "3958c5b7791f5f6120aa54913826d611794d10aa2ee9cfe8d5edbc56f2e9fa0c",
}
PYTHON = {
    "encoder.py": "d5ee915d2934d14147dd027984da3823fc0961d52113df0cf1529a0f2f8056a1",
    "kinematic.py": "161799c34decab9fe5a0453988d60fe44ddf2a106baedd628720296a02a1c6d3",
    "predict.py": "751da16524355d18749a7f053b3a2fbc6719ecef13fa494b70454ea3d38aebd4",
}
NOTICE = f"""# Irism experimental offline pose runtime

The four inference assets in this directory are byte-for-byte copies of
[Irism v0.1.3 for Windows](https://github.com/cuffuuguu/Irism/releases/tag/v0.1.3),
archive `{NAME}.zip`, SHA-256 `{ARCHIVE_SHA256}`.
See SHA256SUMS for file hashes. Packaging does not alter model parameters.

- MiniLM and its tokenizer are licensed under Apache-2.0. See README.md and
  LICENSE-APACHE. Irism fine-tuned the final two blocks and trained the token
  pooling and pose regression layers. See the adapter's SafeTensors metadata
  and MODEL-NOTICES.md for the original revision and modification record.
- The geometry model was trained by Irism on synthetic poses and derived
  motion samples. See MODEL-NOTICES.md for attribution to Ian Mason and the
  100STYLE dataset, CC BY 4.0, source links and the list of changes.
- LICENSE.md covers Irism's own material. Upstream licenses remain in effect.

MODEL-NOTICES.md is the original Windows distribution record. Entries for
photo landmark graphs, Windows DLLs, the Python runtime and optional lookup
tables describe separate components that are not in this pose directory.
"""


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def digest(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def inventory():
    return {**HASHES, "MOBILE-NOTICES.md": sha256(NOTICE.encode()).hexdigest()}


def sums():
    return "".join(f"{h}  {name}\n" for name, h in sorted(inventory().items())).encode()


def tensor_count(path):
    with path.open("rb") as stream:
        length = int.from_bytes(stream.read(8), "little")
        require(0 < length <= 1024**2 and length % 8 == 0, path.name)
        header = json.loads(stream.read(length))
    metadata = header.pop("__metadata__", {})
    if path.name == "language.safetensors":
        require(metadata.get("base_revision") == "86741b4e3f5cb7765a600d3a3d55a0f6a6cb443d"
                and metadata.get("notice") == "MODEL-NOTICES.md", "Missing MiniLM attribution")
    sizes = {"I64": 8, "F32": 4}
    end = 0
    for layer in sorted(header.values(), key=lambda item: item["data_offsets"][0]):
        start, stop = layer["data_offsets"]
        require(start == end and stop - start == math.prod(layer["shape"]) * sizes[layer["dtype"]],
                "Unexpected SafeTensors layout")
        end = stop
    require(8 + length + end == path.stat().st_size, "Incomplete tensor data")
    return len(header)


def verify(folder=OUTPUT):
    """Fail closed on modification or extra assets, including test data."""
    require(folder.resolve() == folder, "Linked model directory")
    require({p.name for p in folder.iterdir()} == set(inventory()) | {"SHA256SUMS"},
            "Missing or unexpected pose files")
    for name, expected in inventory().items():
        file = folder / name
        require(file.resolve() == file and file.is_file() and digest(file) == expected,
                "Changed pose asset " + name)
    checksum = folder / "SHA256SUMS"
    require(checksum.resolve() == checksum and checksum.read_bytes() == sums(), "Invalid inventory")
    counts = [tensor_count(folder / (name + ".safetensors")) for name in ("model", "language", "motion")]
    require(counts == [200, 31, 42], "Wrong tensor count")
    return folder


def export():
    """Idempotent local build. Never mutate an existing pose directory."""
    if OUTPUT.exists():
        return verify()
    require(OUTPUT.resolve() == OUTPUT, "Linked model directory")
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=OUTPUT.parent, prefix="export-") as work:
        stage = Path(work) / "pose"
        stage.mkdir()
        with RELEASE.open("rb") as source:
            require(file_digest(source, "sha256").hexdigest() == ARCHIVE_SHA256,
                    "The Windows ZIP does not match v0.1.3")
            with ZipFile(source) as archive:
                for name in HASHES:
                    member = name if name == "LICENSE.md" else "pose/" + name
                    with archive.open(member) as src, (stage / name).open("xb") as out:
                        shutil.copyfileobj(src, out, length=1024*1024)
        (stage / "MOBILE-NOTICES.md").write_bytes(NOTICE.encode())
        (stage / "SHA256SUMS").write_bytes(sums())
        verify(stage)
        stage.rename(OUTPUT)
    return OUTPUT



def reference(folder):
    # Deliberately use the same Python pipeline for both model locations.
    # This measures packaging fidelity and supplies independent Rust fixtures.
    import torch
    import predict
    import kinematic

    predict.base = predict.encoder.BASE = folder
    predict.load_models.cache_clear()
    prompts = ["Walking with both arms raised", "鏡頭前比ＹＡ，身體前傾。", "右手を上げて振り向く！",
               "두 손을 들고 점프", "朝左侧伸直左手", "Cafe\u0301 on the left."]
    with torch.inference_mode():
        model, head, sd, motion = predict.load_models()

        def regress(texts):
            return predict.regress(model, head, sd, texts) * sd["scale"] + sd["mean"]

        tokens = [list(model.tok.encode_batch([p])[0].ids) for p in prompts]
        goals = [regress([p])[0] for p in prompts]
        semantic = {
            "prompts": prompts, "tokens": tokens, "goals": [g.tolist() for g in goals],
            "batch_tokens": [list(e.ids) for e in model.tok.encode_batch(prompts)],
            "batch_goals": regress(prompts).tolist(),
        }
        seed = 450
        net, _, _, mu, scale, _ = motion
        targets = goals[0].repeat((4, 1))
        noise = torch.randn(4, 58, device="cpu", generator=torch.Generator(device="cpu").manual_seed(seed))
        controls = ((targets - mu) / scale).clamp(-5, 5) * 1.75
        first = net(noise, torch.ones((4, 1)), controls)
        joints = kinematic.generate(None, targets, seed, device="cpu", loaded=motion)
        geometry = {
            "goal": goals[0].tolist(), "noise": noise.tolist(),
            "first": first.tolist(), "joints": joints.tolist(),
        }
        require(joints.shape == (4, 20, 3), "Invalid skeletons")
        return {"semantic": semantic, "motion": geometry}


def compare():
    original = reference(SOURCE / "pose")
    staged = reference(OUTPUT)
    require(original == staged, "Export changed the reference predictions")
    for name, data in staged.items():
        file = OUTPUT.parent / (name + "_fixture.json")
        require(file.resolve() == file, "Linked fixture output")
        file.write_bytes(json.dumps(data, separators=(",", ":"), allow_nan=False).encode("ascii"))
    print("PASS identical CPU reference: six individual and six batched language outputs, "
          "one denoising step and four 20-joint skeletons; fixtures outside the package")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verify-only", action="store_true", help="Check an existing export")
    parser.add_argument("--fixtures", action="store_true",
                        help="Compare v0.1.3 bundled CPU results and write synthetic test vectors")
    args = parser.parse_args()
    result = verify() if args.verify_only else export()
    print("Verified", result, "bytes", sum(p.stat().st_size for p in result.iterdir()), flush=True)
    if args.fixtures:
        original = SOURCE / "pose"
        for name, expected in {**PYTHON, **HASHES}.items():
            path = SOURCE / name if name == "LICENSE.md" else original / name
            require(digest(path) == expected, "Unexpected Windows input " + name)
        subprocess.run([str(original / "runtime/python.exe"), "-I", "-B", "-X", "utf8",
                        str(Path(__file__).resolve()), "--bundled-reference"],
                       check=True, cwd=original, env=dict(os.environ, HF_HUB_OFFLINE="1"))


if __name__ == "__main__":
    if sys.argv[1:] == ["--bundled-reference"]:
        compare()
    else:
        main()

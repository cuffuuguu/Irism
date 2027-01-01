"""Export two fixed NHWC photo models offline from the Windows v0.1.3 kit.

Only target/photo-mobile/photo is intended for the Android package.
--fixtures additionally emits synthetic test vectors outside that directory.
"""
from hashlib import file_digest, sha256
from pathlib import Path
import argparse
import struct
import subprocess
import sys
import tempfile
import zlib

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / 'dist/Irism-0.1.3-win-x64-lite/pose'
OUT = ROOT / 'target/photo-mobile/photo'
ORIGINALS = {
    'detector': ('person_detection_mediapipe',
                 '47fd5599d6fa17608f03e0eb0ae230baa6e597d7e8a2c8199fe00abea55a701f',
                 'cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30'),
    'landmarks': ('pose_estimation_mediapipe',
                  '9d89c599319a18fb7d2e28451a883476164543182bafca5f09eb2cf767ed2f3f',
                  '58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd'),
}
OPS = [b'Conv', b'Depthwise', b'Clip', b'Relu', b'Add', b'Concat',
       b'Pad', b'Resize', b'DepthToSpace', b'MaxPool', b'Sigmoid']
NOTICE = """# Irism experimental photo-to-pose weights

Modified by Irism (2027-01-01) from the OpenCV Zoo MediaPipe models shipped
with Irism 0.1.3. Both original Apache-2.0 licenses are included separately.
Unused branches and layout conversions were removed, the original F32
convolution weights reordered. No training or quantization. Sources:

"""


def digest(path):
    with path.open('rb') as stream:
        return file_digest(stream, 'sha256').hexdigest()


def check(ok, reason):
    if not ok:
        raise ValueError(reason)


def convert(name, graph, fixtures):
    import numpy as np
    import torch
    import photo
    side = 224 if name == 'detector' else 256
    data = np.random.default_rng(105).random((1, side, side, 3), dtype=np.float32)
    if name == 'detector':
        data = 2 * data - 1
    x = torch.from_numpy(data)
    x = x.permute(0, 3, 1, 2) if name == 'detector' else x
    env = {**graph.const, graph.input: x}
    needed = set(graph.outputs[:2])
    for op, inputs, key, attrs in reversed(graph.ops):
        if key in needed:
            needed.update(inputs)
    index = {graph.input: 0}
    operations = []
    for op, inputs, key, a in graph.ops:
        if key not in needed:
            continue
        tensors = [env[k] for k in inputs]
        out = env[key] = photo.evaluate(op, tensors, a)
        # All retained activations are stored as NHWC or flat arrays.
        if op in (b'Transpose', b'Reshape'):
            index[key] = index[inputs[0]]
            continue
        sources = [index[k] for k in inputs if k in index]
        check(1 <= len(sources) <= 3, 'invalid activation count')
        sources += [0] * (3-len(sources))
        kh = stride = 1
        top = left = 0
        raw = b''
        if op == b'Concat':
            check(a[b'axis'] == 1, 'concat axis')
            _, width, channels = out.shape
            height = 1
        elif op == b'Pad' and name == 'landmarks':
            _, height, width, channels = out.shape
        else:
            _, channels, height, width = out.shape
        if op == b'Conv':
            weights, bias = tensors[1:]
            kh, kw = a[b'kernel_shape']
            stride, sw = a[b'strides']
            top, left, _, _ = a.get(b'pads', [0]*4)
            check(kh == kw and sw == stride and a[b'dilations'] == [1,1], 'conv shape')
            if a[b'group'] != 1:
                check(a[b'group'] == channels and weights.shape[1] == 1, 'unsupported grouping')
                op = b'Depthwise'
            raw = bias.numpy().astype('<f4').tobytes() + weights.permute(2,3,1,0).numpy().astype('<f4').tobytes()
        if op == b'Clip':
            check(float(tensors[1]) == 0 and float(tensors[2]) == 6, 'activation interval')
        operations.append(struct.pack('<12I', OPS.index(op), *sources, height, width, channels,
                                      kh, stride, top, left, len(raw)//4) + raw)
        index[key] = len(operations)
    outputs = [index[k] for k in graph.outputs[:2]]
    body = struct.pack('<8s4I', b'IRPHOTO1', side, len(operations), *outputs) + b''.join(operations)
    print(name, len(operations), len(body), sha256(body).hexdigest(), hex(zlib.crc32(body)), flush=True)
    if fixtures:
        original = graph(x)
        for j, key in enumerate(graph.outputs[:2]):
            check(torch.equal(env[key], original[j]), 'graph pruning changed outputs')
            original[j].numpy().astype('<f4').tofile(fixtures / f'{name}.{j}.raw')
        data.astype('<f4').tofile(fixtures / f'{name}.input.raw')
    return body


def main():
    check(digest(BASE/'photo.py') == '59088ea6eb82241a2d9576a8d6036d4744f6a755cc19f8eeab9053aa7983dd8f',
          'Unexpected reference implementation')
    interpreter = BASE / 'runtime/python.exe'
    if Path(sys.executable).resolve() != interpreter.resolve():
        return subprocess.run([str(interpreter), '-I', '-B', '-X', 'utf8', str(Path(__file__).resolve()),
                               *sys.argv[1:]], cwd=BASE).returncode
    import photo
    import torch
    torch.set_num_threads(3)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixtures', action='store_true')
    fixtures = OUT.parent/'fixtures' if parser.parse_args().fixtures else None
    check(OUT.resolve() == OUT, 'Refuse linked output')
    OUT.parent.mkdir(parents=True, exist_ok=True)
    if fixtures:
        fixtures.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=OUT.parent) as folder:
        stage = Path(folder) / 'photo'
        stage.mkdir()
        notice = NOTICE
        for name, (source, sha, license_sha) in ORIGINALS.items():
            license_file = BASE / source / 'LICENSE'
            check(digest(license_file) == license_sha and photo.FILES[source][1] == sha, name)
            (stage / (name+'.bin')).write_bytes(convert(name, photo.Graph(source), fixtures))
            (stage / ('LICENSE-'+name)).write_bytes(license_file.read_bytes())
            notice += f'- [{source}](https://huggingface.co/opencv/{source}) → {name}.bin, LICENSE-{name}. ONNX SHA-256 {sha}\n'
        (stage/'MODEL-NOTICES.md').write_bytes(notice.encode())
        sums = ''.join(f'{digest(p)}  {p.name}\n' for p in sorted(stage.iterdir()))
        (stage/'SHA256SUMS').write_bytes(sums.encode())
        if OUT.exists():
            inventory = lambda d: {p.name:digest(p) for p in d.iterdir()}
            check(inventory(stage) == inventory(OUT), 'Staged files differ, inspect existing files')
        else:
            stage.rename(OUT)
        print(OUT, flush=True)


if __name__ == '__main__':
    sys.exit(main())

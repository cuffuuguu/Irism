"""Offline RGB24 to MediaPipe landmarks, using the two pinned OpenCV Zoo graphs.

stdin: <width:u32le, height:u32le>, then RGB rows without padding.
stdout: one JSON array, at most six poses. No images or prompts are persisted.
Only the ONNX operations used by these exact weights are supported.
"""
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
import struct
import sys

import numpy as np
import torch
import torch.nn.functional as F

BASE = Path(__file__).resolve().parent
DETECT = "person_detection_mediapipe"
POSE = "pose_estimation_mediapipe"
FILES = {
    DETECT: (11990159, "47fd5599d6fa17608f03e0eb0ae230baa6e597d7e8a2c8199fe00abea55a701f"),
    POSE: (5557238, "9d89c599319a18fb7d2e28451a883476164543182bafca5f09eb2cf767ed2f3f"),
}


def varint(buf, pos):
    n = 0
    for shift in range(0, 70, 7):
        octet = buf[pos]
        pos += 1
        n |= (octet & 127) << shift
        if octet < 128:
            return n, pos
    raise ValueError("Invalid protobuf integer")


def message(buf):
    fields = defaultdict(list)
    pos = 0
    while pos < len(buf):
        tag, pos = varint(buf, pos)
        wire = tag & 7
        if wire == 0:
            value, pos = varint(buf, pos)
        else:
            if wire == 2:
                size, pos = varint(buf, pos)
            elif wire in (1, 5):
                size = 8 if wire == 1 else 4
            else:
                raise ValueError("Invalid protobuf field")
            value = buf[pos:pos+size]
            pos += size
        fields[tag >> 3].append(value)
    return fields


def evaluate(op, inputs, attr):
    x = inputs[0]
    if op == b"Conv":
        top, left, bottom, right = attr.get(b"pads", (0, 0, 0, 0))
        if (top, left) != (bottom, right):
            x = F.pad(x, (left, right, top, bottom))
            top = left = 0
        return F.conv2d(x, *inputs[1:], stride=attr[b"strides"], padding=(top, left),
                        dilation=attr[b"dilations"], groups=attr[b"group"])
    if op == b"Clip":
        return x.clamp(inputs[1], inputs[2])
    if op == b"Add":
        return x + inputs[1]
    if op == b"Relu":
        return x.relu()
    if op == b"Transpose":
        return x.permute(attr[b"perm"])
    if op == b"Reshape":
        return x.reshape(inputs[1].tolist())
    if op == b"Concat":
        return torch.cat(inputs, dim=attr[b"axis"])
    if op == b"Pad":
        pads = inputs[1].reshape(2, -1).flip(1).T.flatten().tolist()
        return F.pad(x, pads)
    if op == b"DepthToSpace":
        # ONNX DCR, unlike the CRD order in torch.pixel_shuffle.
        b, c, h, w = x.shape
        r = attr[b"blocksize"]
        return x.reshape(b, r, r, -1, h, w).permute(0, 3, 4, 1, 5, 2).reshape(b, c//(r*r), h*r, w*r)
    if op == b"Resize":
        return F.interpolate(x, size=inputs[3][-2:].tolist(), mode="bilinear", align_corners=False)
    if op == b"MaxPool":
        return F.max_pool2d(x, attr[b"kernel_shape"], attr[b"strides"])
    if op == b"Sigmoid":
        return x.sigmoid()
    raise ValueError("Unsupported operator")


class Graph:
    def __init__(self, name):
        size, digest = FILES[name]
        with (BASE / name / f"{name}_2023mar.onnx").open("rb") as stream:
            raw = stream.read(size + 1)
        if len(raw) != size or hashlib.sha256(raw).hexdigest() != digest:
            raise ValueError("Unexpected model content")
        graph = message(message(raw)[7][0])
        self.input = message(graph[11][0])[1][0]
        # Discard mask and heatmap branches. They do not feed the requested outputs.
        indices = (1, 0) if name == DETECT else (0, 1, 4)
        self.outputs = [message(graph[12][i])[1][0] for i in indices]
        needed = set(self.outputs)
        self.ops = []
        self.uses = Counter()
        for data in reversed(graph[1]):
            node = message(data)
            key = node[2][0]
            if key not in needed:
                continue
            attrs = {}
            for entry in node[5]:
                a = message(entry)
                attrs[a[1][0]] = a[8] if 8 in a else (a[3] if 3 in a else a[4])[0]
            self.ops.append((node[4][0], node[1], key, attrs))
            needed.update(node[1])
            self.uses.update(node[1])
        self.ops.reverse()
        self.const = {}
        for data in graph[5]:
            t = message(data)
            if t[8][0] in needed:
                dtype = {1: "<f4", 7: "<i8"}[t[2][0]]
                arr = np.frombuffer(t[9][0], dtype=dtype).reshape(t[1]).copy()
                self.const[t[8][0]] = torch.from_numpy(arr)

    def __call__(self, x):
        remaining = self.uses.copy()
        env = self.const.copy()
        env[self.input] = x
        for op, keys, output, attributes in self.ops:
            env[output] = evaluate(op, [env[k] for k in keys], attributes)
            for key in keys:
                remaining[key] -= 1
                if not remaining[key] and key not in self.outputs:
                    del env[key]
        return [env[o] for o in self.outputs]


def anchors():
    grids = []
    for n, repeats in [(28, 2), (14, 2), (7, 6)]:
        t = (torch.arange(n) + .5) * (224 / n)
        y, x = torch.meshgrid(t, t, indexing="ij")
        grids.append(torch.stack((x, y), dim=-1).reshape(-1, 2).repeat_interleave(repeats, 0))
    return torch.cat(grids)


def detect(image, network):
    h, w = image.shape[-2:]
    scale = 224 / max(h, w)
    rh, rw = max(1, int(h * scale)), max(1, int(w * scale))
    top, left = (224 - rh) // 2, (224 - rw) // 2
    resized = F.interpolate(image, (rh, rw), mode="bilinear", align_corners=False)
    blob = F.pad(2 * resized - 1, (left, 224-rw-left, top, 224-rh-top))
    delta, scores = network(blob)
    scores = scores.flatten().sigmoid()
    idx = torch.where(scores >= .5)[0]
    if idx.numel() == 0:
        return []
    idx = idx[scores[idx].argsort(descending=True)]
    xy = anchors()[idx] - torch.tensor([left, top])
    delta = delta[0, idx]
    center = xy + delta[:, :2]
    half = delta[:, 2:4] / 2
    lo, hi = center - half, center + half
    area = (hi - lo).prod(1)
    rois = (xy[:, None] + delta[:, 4:].reshape(-1, 4, 2)) * torch.tensor([w/rw, h/rh])
    keep = []
    for i in range(len(idx)):
        if area[i] <= 0:
            continue
        if keep:
            common = (torch.minimum(hi[keep], hi[i]) - torch.maximum(lo[keep], lo[i])).clamp_min(0).prod(1)
            if (common > .30 * (area[keep] + area[i] - common)).any():
                continue
        keep.append(i)
        if len(keep) == 12:
            break
    return [(float(scores[idx[i]]), rois[i]) for i in keep]


def candidates(image, network):
    """A 224px full-frame pass plus at most nine overlapping crops.

    When a subject is small the detector can miss it entirely. Person
    keypoints are mapped back before cropping for the pose network so an
    arm/leg that falls outside a detection tile remains available.
    """
    h, w = image.shape[-2:]
    boxes = detect(image, network)
    extent = max(h, w)
    if extent >= 320 and len(boxes) < 6:
        tile = (extent + 1) // 2

        def spans(n):
            if n <= tile * 1.10:
                return [(0, n)]
            return [(i, i + tile) for i in (0, (n-tile)//2, n-tile)]

        for y, end_y in spans(h):
            for x, end_x in spans(w):
                window = image[:, :, y:end_y, x:end_x]
                for score, roi in detect(window, network):
                    if score >= .60:
                        boxes.append((score, roi + torch.tensor([x, y])))

    unique = []
    for score, roi in sorted(boxes, key=lambda pair: -pair[0]):
        # Compare hip and shoulder centers, not rectangular body bounds.
        # Arms of nearby subjects frequently overlap in the photo.
        radius = (roi[0] - roi[1]).norm()
        if any((roi[0] - other[0]).norm() < .22 * radius and
               (roi[2] - other[2]).norm() < .18 * radius for _, other in unique):
            continue
        unique.append((score, roi))
        if len(unique) == 12:
            break
    return unique


def landmarks(image, network, roi):
    h, w = image.shape[-2:]
    hip, top = roi[:2]
    axis = top - hip
    radius = axis.norm()
    if not 5 < radius < 3 * max(h, w):
        return None
    # Columns of local coordinates expressed in the original photo frame.
    dx, dy = axis / radius
    basis = torch.tensor([[-dy, dx], [-dx, -dy]])
    t = (torch.arange(256) + .5 - 128) * (radius / 128)
    y, x = torch.meshgrid(t, t, indexing="ij")
    coords = torch.stack((x, y), dim=-1) @ basis + hip
    grid = coords * torch.tensor([2/w, 2/h]) - 1
    crop = F.grid_sample(image, grid[None], align_corners=False)
    points, confidence, world = network(crop.permute(0, 2, 3, 1))
    score = confidence.item()
    if not .5 <= score <= 1:
        return None
    points = points.reshape(-1, 5)[:33].clone()
    world = world.reshape(-1, 3)[:33].clone()
    points[:, :2] = ((points[:, :2] - 128) * (radius/128) @ basis + hip) / torch.tensor([w, h])
    points[:, 2] *= radius / (128*w)
    points[:, 3:] = points[:, 3:].sigmoid()
    world[:, :2] = world[:, :2] @ basis
    if not torch.isfinite(points).all() or not torch.isfinite(world).all():
        return None
    return score, points, world


@torch.inference_mode()
def estimate(rgb):
    torch.set_num_threads(3)
    h, w = rgb.shape[:2]
    if np.ptp(rgb.reshape(-1, 3), axis=0).max() < 3:
        return []
    image = torch.from_numpy(rgb).permute(2, 0, 1)[None].float() / 255.
    boxes = candidates(image, Graph(DETECT))
    if not boxes:
        return []
    model = Graph(POSE)
    accepted = []
    centers = []
    for detector_score, roi in boxes:
        result = landmarks(image, model, roi)
        if result is None:
            continue
        score, points, world = result
        # When a tile cuts through a body the detector may infer a second,
        # shorter torso for the very same head and shoulders.
        xy = points[:, :2] * torch.tensor([w, h])
        torso = xy[[11, 12, 23, 24]]
        upper = torch.stack((xy[0], torso[:2].mean(0)))
        size = (torso[:2] - torso[2:]).norm(dim=1).mean()
        if any((torso - prev).norm(dim=1).mean() < .25 * min(length, size) or
               (upper - head).norm(dim=1).max() < .24 * max(length, size)
               for prev, head, length in centers):
            continue
        centers.append((torso, upper, size))
        accepted.append(dict(score=min(detector_score, score), points=points.tolist(), world=world.tolist()))
        if len(accepted) == 6:
            break
    return sorted(accepted, key=lambda person: -person["score"])


def main():
    stream = sys.stdin.buffer
    w, h = struct.unpack("<II", stream.read(8))
    if not (1 <= w <= 2048 and 1 <= h <= 2048):
        raise ValueError("Invalid dimensions")
    data = stream.read(3*w*h + 1)
    if len(data) != 3*w*h:
        raise ValueError("Invalid RGB buffer")
    rgb = np.frombuffer(data, dtype=np.uint8).reshape(h, w, 3).copy()
    sys.stdout.write(json.dumps(estimate(rgb), allow_nan=False, separators=(",", ":")))


if __name__ == "__main__":
    main()

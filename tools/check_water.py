"""Compare decoded pixels, independently of PNG ancillary metadata."""
from pathlib import Path
from hashlib import sha256
from PIL import Image, ImageChops
from sys import argv

base = Path(__file__).resolve().parents[1] / "target" / "watercolor"
count = 0
for before in sorted(base.glob("water-before-*.png")):
    other = before.with_name(before.name.replace("before", argv[1] if len(argv) > 1 else "vector"))
    with Image.open(before) as a, Image.open(other) as b:
        assert a.size == b.size == (2048, 2048) and a.mode == b.mode == "RGBA"
        pixels_a = a.tobytes()
        pixels_b = b.tobytes()
        assert pixels_a == pixels_b, (before, ImageChops.difference(a, b).getextrema())
        print(other.name, sha256(pixels_a).hexdigest(), "RGBA exact")
        count += 1
assert count == 8

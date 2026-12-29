"""Check decoded data, allowing independently generated profile headers."""
from pathlib import Path
from PIL import Image
from psd_tools import PSDImage
from psd_tools.constants import Resource

BASE = Path(__file__).resolve().parents[1]
OLDER = BASE / "verification" / "interchange"
NEWER = BASE / "target" / "interchange"


def compare_icc(first, second):
    assert first and second
    assert len(first) == len(second)
    changed = [i for i in range(len(first)) if first[i] != second[i]]
    print("ICC bytes that differ", changed[:25])
    # Creation time and the profile ID. All profile tags must match.
    assert all(i in range(24, 36) or i in range(84, 100) for i in changed)


def pixels(im):
    return None if im is None else (im.mode, im.size, im.tobytes())


def layers(file):
    for layer in file.descendants():
        desc = (layer.name, layer.bbox, layer.opacity, layer.visible,
                layer.blend_mode, layer.clipping, layer.is_group())
        mask = layer.mask.topil() if layer.has_mask() else None
        yield desc, pixels(layer.topil()), pixels(mask)


if __name__ == "__main__":
    with Image.open(OLDER / "layered.png") as a, Image.open(NEWER / "layered.png") as b:
        assert pixels(a) == pixels(b)
        compare_icc(a.info.get("icc_profile"), b.info.get("icc_profile"))
        print("layered.png decoded pixels match")
    for name in ("layered.psd", "layered.psb", "parts.psd", "large.psb"):
        a = PSDImage.open(OLDER / name)
        b = PSDImage.open(NEWER / name)
        assert (a.size, a.depth, a.color_mode) == (b.size, b.depth, b.color_mode)
        assert list(layers(a)) == list(layers(b))
        assert pixels(a.topil()) == pixels(b.topil())
        compare_icc(a.image_resources.get_data(Resource.ICC_PROFILE),
                    b.image_resources.get_data(Resource.ICC_PROFILE))
        print(name, "layers, masks and flattened preview match")

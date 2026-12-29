"""Independent readers for the exported interchange suite, run with py-cuff sandbox."""
from pathlib import Path
from io import BytesIO
from PIL import Image, ImageCms

BASE = Path(__file__).resolve().parents[1]
OUT = BASE / "target" / "interchange"
JAPAN = (BASE / "core" / "resources" / "JapanColor2011Coated.icc").read_bytes()

def check_chart(space, extension):
    path = OUT / f"{space}-chart.{extension}"
    with Image.open(path) as im:
        im.load()
        assert im.size == (384, 256), (path, im.size)
        raw = im.info.get("icc_profile")
        assert raw, (path, "missing profile")
        profile = ImageCms.ImageCmsProfile(BytesIO(raw))
        description = ImageCms.getProfileDescription(profile).strip()
        if extension not in ("webp",):
            dpi = im.info.get("dpi", ())
            assert dpi and all(abs(float(d) - 350) < 1 for d in dpi), (path, dpi)
        if space == "cmyk":
            assert im.mode == "CMYK" and raw == JAPAN
            assert im.getpixel((160, 160))[3] > 120
            assert max(im.getpixel((64, 160))) < 10
            preview = ImageCms.profileToProfile(im, profile, ImageCms.createProfile("sRGB"), outputMode="RGB", renderingIntent=1)
            r,g,b = preview.getpixel((50, 50))
            assert r > 180 and r > max(g, b) + 90, (r,g,b)
        else:
            if extension != "jpg":
                assert im.mode == "RGBA" and im.getpixel((300, 200)) == (25, 75, 114, 128)
            assert im.getpixel((50,50))[0] > 235
        print(f"{path.name} {im.mode} {im.size} {description} OK")

if __name__ == "__main__":
    for suffix in ("png", "webp", "jpg", "tif"):
        check_chart("rgb", suffix)
    for suffix in ("jpg", "tif"):
        check_chart("cmyk", suffix)
    from psd_tools import PSDImage
    from psd_tools.constants import ColorMode, Resource
    for suffix in ("psd", "psb"):
        f = PSDImage.open(OUT / ("layered." + suffix))
        assert f.size == (384,256)
        assert f.color_mode == ColorMode.RGB and f.depth == 8
        assert f.image_resources.get_data(Resource.ICC_PROFILE)
        assert len(f) == 1 and f[0].is_group()
        children = list(f[0])
        names = [el.name for el in children]
        assert names == ["色票・swatches", "眼睛", "高光", "HIDDEN"], names
        assert not children[-1].visible
        assert children[1].has_mask() and children[1].opacity == 180
        assert children[2].clipping
        print("layered",suffix, "group, Unicode, mask, clipping, visibility, profile OK")
        p = PSDImage.open(OUT / ("cmyk-chart." + suffix))
        assert p.color_mode == ColorMode.CMYK and p.depth == 8
        assert p.image_resources.get_data(Resource.ICC_PROFILE) == JAPAN
        print("cmyk",suffix,"CMYK and profile OK")
    p = PSDImage.open(OUT / "parts.psd")
    assert [layer.name for layer in p] == ["色票・swatches","眼睛"]
    assert p.depth == 8 and p.color_mode == ColorMode.RGB
    assert all(not layer.has_mask() and not layer.clipping and layer.visible for layer in p)
    assert p[1].topil().getchannel("A").getextrema()[0] == 0
    assert PSDImage.open(OUT / "large.psb").size == (30017,23)
    print("RGB parts and large PSB OK")

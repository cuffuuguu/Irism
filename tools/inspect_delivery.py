"""Independently decode the synthetic pages and vertical strip from delivery.rs."""

from io import BytesIO
from pathlib import Path
from sys import argv
from PIL import Image, ImageCms
from pypdf import PdfReader

BASE = Path(__file__).resolve().parents[1]
ROOT = Path(argv[1]) if len(argv) > 1 else BASE / "target" / "delivery-proof"
JAPAN = (BASE / "core" / "resources" / "JapanColor2011Coated.icc").read_bytes()
SIZES = [(600, 900), (750, 525)]
FIRST = bytes([34, 71, 110]) * (600 * 450) + bytes([237, 163, 66]) * (600 * 450)
SECOND = bytes([45, 144, 101]) * (750 * 525)


def close(actual, expected):
    assert len(actual) == len(expected)
    assert all(abs(float(a) - b) < 0.00001 for a, b in zip(actual, expected)), (actual, expected)


def check_book(cmyk):
    path = ROOT / ("print.pdf" if cmyk else "book.pdf")
    pdf = PdfReader(path, strict=True)
    assert len(pdf.pages) == 2
    assert [item.title for item in pdf.outline] == ["扉頁 (01)", "見開き"]
    for n, page in enumerate(pdf.pages):
        width, height = SIZES[n]
        margin = 3.6 if cmyk else 0.0
        trim = 10.8 if cmyk else 0.0
        mw, mh = width * 72 / 300 + 2 * margin, height * 72 / 300 + 2 * margin
        for box, inset in [(page.mediabox, 0), (page.bleedbox, margin), (page.trimbox, trim)]:
            close(box, (inset, inset, mw - inset, mh - inset))
        assert page.user_unit == 1
        commands = page.get_contents().operations
        assert [op for _, op in commands] == [b"q", b"cm", b"Do", b"Q"]
        close(commands[1][0], (width * 0.24, 0, 0, height * 0.24, margin, margin))
        image = page["/Resources"]["/XObject"]["/Art"]
        assert (image["/Width"], image["/Height"]) == (width, height)
        assert image["/BitsPerComponent"] == 8
        icc = image["/ColorSpace"]
        assert icc[0] == "/ICCBased"
        profile = icc[1].get_object()
        data = image.get_data()
        if cmyk:
            assert profile["/N"] == 4 and profile.get_data() == JAPAN
            assert len(data) == width * height * 4
            rgb = ImageCms.profileToProfile(
                Image.frombytes("CMYK", (width, height), data),
                ImageCms.ImageCmsProfile(BytesIO(JAPAN)),
                ImageCms.createProfile("sRGB"), outputMode="RGB", renderingIntent=1
            )
            for y in [0, height - 1]:
                pixel = rgb.getpixel((1, y))
                if n == 1:
                    assert pixel[1] > max(pixel[0], pixel[2])
                elif y == 0:
                    assert pixel[2] > pixel[0] + 30
                else:
                    assert pixel[0] > pixel[2] + 80
        else:
            assert profile["/N"] == 3
            expected = [FIRST, SECOND][n]
            assert data == expected
            with Image.open(ROOT / f"page_{n+1:03}.png") as im:
                assert im.size == (width, height)
                assert im.convert("RGB").tobytes() == expected
        print(path.name, n + 1, width, height, "pixels, profile, bookmark, media, bleed and trim OK")


def check_strip():
    files = sorted(ROOT.glob("strip_*.png"))
    assert [f.name for f in files] == [f"strip_{i:03}.png" for i in range(28, 36)]
    count = 0
    for i, path in enumerate(files):
        height = 1280 if i < 7 else 10003 - 1280 * 7
        with Image.open(path) as im:
            assert im.size == (800, height)
            rgb = im.convert("RGB")
            if i:
                assert rgb.crop((0, 0, 800, 10)).tobytes() == bytes([55, 126, 206]) * 8000
            if i < 7:
                assert rgb.crop((0, height-10, 800, height)).tobytes() == bytes([187, 57, 78]) * 8000
            count += height
    assert count == 10003
    print("8 slices, 7 red/blue seam pairs, all 10003 rows, no end padding OK")


if __name__ == "__main__":
    assert (ROOT / "book.irsp").stat().st_size > 0
    assert (ROOT / "strip.irsp").stat().st_size > 0
    check_book(False)
    check_book(True)
    check_strip()

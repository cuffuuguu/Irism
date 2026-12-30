"""Regenerate irism.ico from the selected B2 artwork. Run with NumPy and Pillow. No artwork inputs."""
from pathlib import Path
import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
INK = (33, 40, 47)
PAPER = (248, 246, 239)

SPECTRUM = [(0, 186, 172), (32, 128, 220), (129, 76, 199), (234, 73, 112), (253, 177, 50)]

def rim(a):
    """Return to teal through mint at the join, without a visible seam."""
    colors = [(22, 211, 186), (66, 175, 254), (165, 121, 251),
              (249, 92, 151), (255, 189, 61), (98, 220, 139)]
    t = (a / (2*np.pi) + .43) % 1
    stops = np.linspace(0, 1, len(colors)+1)
    return np.stack([np.interp(t, stops, channel)
                     for channel in zip(*colors, colors[0])], axis=-1)

def wash(t):
    return np.stack([np.interp(t, np.linspace(0, 1, len(tones)), tones)
                     for tones in zip(*SPECTRUM)], axis=-1)

def dry(t, d, fine):
    """Long unpainted grooves near the lifted end of the stroke."""
    rng = np.random.default_rng(93)
    keep = np.ones_like(t, dtype=bool)
    for mid, start, thick in [(0.76, .32, .091), (0.64, .64, .043),
                               (-.54, .45, .128), (-.79, .69, .059)]:
        groove = mid + (.12 * t + .038 * np.sin(12*t)) * np.sign(mid)
        keep &= abs(d - groove) > (t - start) * thick
    if fine:
        for _ in range(19):
            mid, start, thick = rng.uniform([-.98, .48, .004], [1, .94, .04])
            keep &= abs(d - mid - .03*np.sin(14*t + mid)) > (t - start) * thick
    return keep

def draw(n):
    m = n * (8 if n < 96 else 3)
    z = (np.arange(m) + .5) * 2 / m - 1
    x, y = np.meshgrid(z, z)
    r = np.hypot(x, y)
    a = np.arctan2(y, x)
    rgba = np.zeros((m,m,4), dtype=np.uint8)
    rgba[:,:,:3] = INK
    # An oblique, slightly bowed cut through a pool of ink.
    u = .80*x - .60*y
    v = .60*x + .80*y
    cut = v + .212 - .34*u*u
    edge = .86 + .009*np.sin(6*a) - .007*np.cos(9*a)
    gap = .081 if n < 40 else .055
    mask = (r < edge) & (r > .26) & (abs(cut) > gap)
    accent = cut > gap
    rgba[accent,:3] = wash((u[accent]+.86)/1.61)
    if n >= 40:
        mask &= dry((u+1)*.5, (cut+gap)*3.5+1, n >= 96) | (cut > 0)
    # The ring follows the hand-drawn contour all the way around. Ensure
    # one full pixel survives the small taskbar rasterisations.
    outer = edge + .062
    ring = (r < outer) & (r >= outer - max(.068, 2.20/n))
    rgba[~mask, :3] = PAPER
    rgba[ring, :3] = rim(a[ring])
    rgba[r < outer, 3] = 255
    return Image.fromarray(rgba).resize((n,n), Image.Resampling.LANCZOS)


if __name__ == "__main__":
    frames = [draw(n) for n in (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)]
    frames[-1].save(HERE / "irism.ico", sizes=[im.size for im in frames],
                    append_images=frames[:-1])

"""Regenerate the desktop icons: uv run --with resvg-py --with pillow scripts/icons.py"""

from io import BytesIO
from pathlib import Path

import resvg_py
from PIL import Image

assets = Path(__file__).resolve().parents[1] / "assets"


def render(style=None):
    # resvg renders the SVG's Gaussian shadows and bevels before downsampling.
    png = resvg_py.svg_to_bytes(svg_path=str(assets / "icon.svg"), style_sheet=style)
    return Image.open(BytesIO(png))


mac = render()
# Give the nib a little more weight at taskbar sizes.
small = render("""
    #bloom { transform: translate(512 512) scale(1.22) translate(-512 -512); }
    #split, #vent { fill: #514453; stroke: #514453; stroke-width: 12; }
    #vent { stroke-width: 28; }
    #pen use { stroke: #998c85; stroke-width: 14; }
""")


def frame(size, inset=0):
    source = small if size <= 48 else mac
    box = (inset, inset, source.width - inset, source.height - inset)
    return source.resize((size, size), Image.Resampling.LANCZOS, box=box)


# Windows uses a tighter crop; the SVG already includes the macOS safe area.
frames = [frame(n, 88) for n in (16, 20, 24, 32, 40, 48, 64, 128, 256)]
frames[-1].save(assets / "icon.ico", sizes=[im.size for im in frames], append_images=frames[:-1])
mac.save(assets / "icon.icns", append_images=[frame(n) for n in (32, 64, 128, 256, 512)])

"""Build Agent Dock PNG/ICO/ICNS from scripts/icon-master.png."""

from __future__ import annotations

import struct
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageOps

ROOT = Path(__file__).resolve().parents[1]
MASTER = ROOT / "scripts" / "icon-master.png"
OUT = ROOT / "src-tauri" / "icons"


def write_icns(path: Path, png_by_type: dict[str, bytes]) -> None:
    chunks = b"".join(
        tag.encode("ascii") + struct.pack(">I", 8 + len(data)) + data for tag, data in png_by_type.items()
    )
    path.write_bytes(b"icns" + struct.pack(">I", 8 + len(chunks)) + chunks)


def write_ico(path: Path, images: list[tuple[int, bytes]]) -> None:
    offset = 6 + 16 * len(images)
    entries = []
    for size, png in images:
        entries.append((size, offset, png))
        offset += len(png)
    data = struct.pack("<HHH", 0, 1, len(images))
    for size, offset, png in entries:
        data += struct.pack("<BBBBHHII", size if size < 256 else 0, size if size < 256 else 0, 0, 0, 1, 32, len(png), offset)
    for _, _, png in entries:
        data += png
    path.write_bytes(data)


def make_rounded_mask(size: int, radius: float, inset: float = 0.0) -> Image.Image:
    scale = 4
    hi = size * scale
    pad = round(inset * scale)
    r = max(0, round((radius - inset) * scale))
    mask = Image.new("L", (hi, hi), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        (pad, pad, hi - 1 - pad, hi - 1 - pad), radius=r, fill=255
    )
    return mask.resize((size, size), Image.Resampling.LANCZOS)


def apply_squircle_and_rim(image: Image.Image) -> Image.Image:
    """Apply anti-aliased 22% squircle mask and subtle inner edge rim for dark-surface contrast."""
    size = image.size[0]
    radius = size * 0.22
    outer_mask = make_rounded_mask(size, radius, inset=0.0)

    # Subtle 1px-equivalent inner highlight rim (stronger at top, softer at bottom)
    rim_width = max(1.0, size * 0.0045)
    inner_mask = make_rounded_mask(size, radius, inset=rim_width)
    rim_ring = ImageChops.subtract(outer_mask, inner_mask)

    rim_grad = Image.new("RGBA", (1, size))
    gpx = rim_grad.load()
    for y in range(size):
        t = y / max(1, size - 1)
        alpha = round((0.18 * (1.0 - t) + 0.06 * t) * 255)
        gpx[0, y] = (232, 245, 244, alpha)
    rim_fill = rim_grad.resize((size, size), Image.Resampling.BILINEAR)

    rim_layer = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    rim_layer.paste(rim_fill, (0, 0), rim_ring)

    result = image.copy()
    result.alpha_composite(rim_layer)
    result.putalpha(ImageChops.multiply(result.getchannel("A"), outer_mask))
    return result


def load_master() -> Image.Image:
    with Image.open(MASTER) as image:
        side = max(image.size)
        return ImageOps.pad(image.convert("RGBA"), (side, side), color=(0, 0, 0, 0))


def encode_png(master: Image.Image, size: int) -> bytes:
    # Resize full-bleed artwork first, then apply crisp per-size squircle mask and subtle rim.
    image = master.resize((size, size), Image.Resampling.LANCZOS)
    image = apply_squircle_and_rim(image)
    buffer = BytesIO()
    image.save(buffer, format="PNG")
    return buffer.getvalue()


def main() -> None:
    master = load_master()
    OUT.mkdir(parents=True, exist_ok=True)
    named = {
        "16x16.png": 16,
        "24x24.png": 24,
        "32x32.png": 32,
        "48x48.png": 48,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "icon.png": 512,
    }
    pngs = {size: encode_png(master, size) for size in (*named.values(), 64, 1024)}
    for name, size in named.items():
        (OUT / name).write_bytes(pngs[size])
    write_ico(
        OUT / "icon.ico",
        [
            (16, pngs[16]),
            (24, pngs[24]),
            (32, pngs[32]),
            (48, pngs[48]),
            (256, pngs[256]),
        ],
    )
    write_icns(
        OUT / "icon.icns",
        {
            "ic07": pngs[128],
            "ic08": pngs[256],
            "ic09": pngs[512],
            "ic10": pngs[1024],
            "ic11": pngs[32],
            "ic12": pngs[64],
            "ic13": pngs[256],
            "ic14": pngs[512],
        },
    )
    print(f"wrote icons to {OUT}")


if __name__ == "__main__":
    main()

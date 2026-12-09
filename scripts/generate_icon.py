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


def load_master() -> Image.Image:
    with Image.open(MASTER) as image:
        side = max(image.size)
        tile = ImageOps.pad(image.convert("RGBA"), (side, side), color=(0, 0, 0, 0))

    # Match the 22% corner radius of the approved Folded Sail preview.
    mask = Image.new("L", tile.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        (0, 0, side - 1, side - 1), radius=round(side * 0.22), fill=255
    )
    tile.putalpha(ImageChops.multiply(tile.getchannel("A"), mask))
    return tile


def encode_png(master: Image.Image, size: int) -> bytes:
    image = master.resize((size, size), Image.Resampling.LANCZOS)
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

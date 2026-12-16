"""Generate the Islet Pet app icon (original artwork, no third-party assets)."""
from PIL import Image, ImageDraw, ImageFilter
import os, subprocess, sys

S = 1024
OUT = os.path.join(os.path.dirname(__file__), "..", "apps", "desktop", "src-tauri", "icons")
os.makedirs(OUT, exist_ok=True)

# Vertical gradient inside a rounded square.
base = Image.new("RGBA", (S, S), (0, 0, 0, 0))
grad = Image.new("RGBA", (S, S))
gp = grad.load()
for y in range(S):
    t = y / (S - 1)
    r = int(10 + 10 * t)
    g = int(18 + 14 * t)
    b = int(34 + 20 * t)
    for x in range(S):
        gp[x, y] = (r, g, b, 255)
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle((62, 62, S - 62, S - 62), radius=228, fill=255)
base.paste(grad, (0, 0), mask)

# Soft aurora glow behind the creature.
glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
gd = ImageDraw.Draw(glow)
gd.ellipse((170, 330, 854, 850), fill=(60, 220, 190, 70))
gd.ellipse((250, 250, 780, 700), fill=(90, 160, 255, 55))
glow = glow.filter(ImageFilter.GaussianBlur(90))
base = Image.alpha_composite(base, Image.composite(glow, Image.new("RGBA", (S, S), (0, 0, 0, 0)), mask))

d = ImageDraw.Draw(base)

# Island pill (the "island" the creature lives on).
d.rounded_rectangle((228, 596, 796, 716), radius=60, fill=(8, 14, 24, 220), outline=(124, 242, 212, 110), width=5)
d.ellipse((272, 640, 292, 660), fill=(124, 242, 212, 255))
d.rounded_rectangle((320, 642, 610, 660), radius=9, fill=(255, 255, 255, 46))

# Blob body.
d.ellipse((302, 300, 722, 690), fill=(124, 242, 212, 255))
d.ellipse((360, 322, 600, 500), fill=(176, 255, 235, 255))
# Little ears / tufts.
d.ellipse((320, 300, 430, 400), fill=(124, 242, 212, 255))
d.ellipse((594, 300, 704, 400), fill=(124, 242, 212, 255))
d.ellipse((330, 318, 414, 392), fill=(255, 160, 200, 230))
d.ellipse((610, 318, 694, 392), fill=(255, 160, 200, 230))

# Eyes.
d.ellipse((402, 430, 470, 520), fill=(12, 22, 36, 255))
d.ellipse((554, 430, 622, 520), fill=(12, 22, 36, 255))
d.ellipse((424, 448, 452, 476), fill=(255, 255, 255, 255))
d.ellipse((576, 448, 604, 476), fill=(255, 255, 255, 255))
# Cheeks + smile.
d.ellipse((352, 540, 420, 578), fill=(255, 150, 190, 130))
d.ellipse((604, 540, 672, 578), fill=(255, 150, 190, 130))
d.arc((456, 510, 568, 604), start=20, end=160, fill=(12, 22, 36, 255), width=12)

# Sparkles.
for (cx, cy, r) in [(806, 214, 18), (190, 300, 11), (826, 468, 9)]:
    d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=(255, 255, 255, 210))

icon = base.resize((1024, 1024), Image.LANCZOS)
icon.save(os.path.join(OUT, "app-icon.png"))
for name, size in [("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256), ("icon.png", 512)]:
    icon.resize((size, size), Image.LANCZOS).save(os.path.join(OUT, name))
icon.save(os.path.join(OUT, "icon.ico"), sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])

# ICNS via iconutil (macOS).
iconset = os.path.join(OUT, "IsletPet.iconset")
os.makedirs(iconset, exist_ok=True)
for size in [16, 32, 128, 256, 512]:
    icon.resize((size, size), Image.LANCZOS).save(os.path.join(iconset, f"icon_{size}x{size}.png"))
    icon.resize((size * 2, size * 2), Image.LANCZOS).save(os.path.join(iconset, f"icon_{size}x{size}@2x.png"))
try:
    subprocess.run(["iconutil", "-c", "icns", iconset, "-o", os.path.join(OUT, "icon.icns")], check=True)
except Exception as e:  # pragma: no cover - only on non-macOS build hosts
    print("iconutil unavailable, skipping icns:", e, file=sys.stderr)
print("icons written to", OUT)

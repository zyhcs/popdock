"""Generate the PopDock app/tray icons (run once, committed output is in src-tauri/icons)."""

from PIL import Image, ImageDraw
import os

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.abspath(os.path.join(HERE, "..", "src-tauri", "icons"))
os.makedirs(OUT, exist_ok=True)

S = 2048  # working size, downscaled with LANCZOS


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def make_icon():
    c1, c2, c3 = (99, 102, 241), (168, 85, 247), (236, 72, 153)
    g = 512
    grad = Image.new("RGB", (g, g))
    px = grad.load()
    for y in range(g):
        for x in range(g):
            t = (x + y) / (2 * g - 2)
            c = lerp(c1, c2, t / 0.55) if t < 0.55 else lerp(c2, c3, (t - 0.55) / 0.45)
            px[x, y] = c
    grad = grad.resize((S, S), Image.LANCZOS)

    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, S - 1, S - 1], radius=460, fill=255)
    img.paste(grad, (0, 0), mask)

    dr = ImageDraw.Draw(img)
    # selection rectangle
    dr.rounded_rectangle([430, 340, 1618, 980], radius=120, outline=(255, 255, 255, 255), width=96)
    # text lines inside the selection
    dr.rounded_rectangle([650, 540, 1400, 612], radius=36, fill=(255, 255, 255, 240))
    dr.rounded_rectangle([650, 710, 1160, 782], radius=36, fill=(255, 255, 255, 195))
    # floating action bar
    dr.rounded_rectangle([400, 1160, 1648, 1500], radius=150, fill=(255, 255, 255, 255))
    for cx, col in ((720, c1), (1024, c2), (1328, c3)):
        r = 82
        dr.ellipse([cx - r, 1330 - r, cx + r, 1330 + r], fill=col + (255,))
    return img


def main():
    icon = make_icon()
    icon.resize((512, 512), Image.LANCZOS).save(os.path.join(OUT, "icon.png"))
    icon.resize((256, 256), Image.LANCZOS).save(os.path.join(OUT, "128x128@2x.png"))
    icon.resize((128, 128), Image.LANCZOS).save(os.path.join(OUT, "128x128.png"))
    icon.resize((32, 32), Image.LANCZOS).save(os.path.join(OUT, "32x32.png"))
    icon.resize((256, 256), Image.LANCZOS).save(
        os.path.join(OUT, "icon.ico"),
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    print("icons written to", OUT)


if __name__ == "__main__":
    main()

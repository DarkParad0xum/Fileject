"""Fileject-Symbol zeichnen: blauer abgerundeter Kasten, zwei Übertragungspfeile.

Aufruf: python -I make_icon.py <zielordner>
Schreibt fileject.png (256 px) und fileject.ico (16, 20, 24, 32, 40, 48, 64, 128, 256).
Gezeichnet wird je Größe mit 8-fachem Überabtasten, kleine Größen mit dickeren Strichen.
"""
import sys
from PIL import Image, ImageDraw

out = sys.argv[1]


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def draw(size):
    ss = 8
    S = size * ss
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    # Hintergrund: Verlauf von hellem zu dunklem Blau, abgerundet
    top, bottom = (58, 140, 230), (18, 78, 170)
    grad = Image.new("RGBA", (S, S))
    gd = ImageDraw.Draw(grad)
    for y in range(S):
        gd.line([(0, y), (S, y)], fill=lerp(top, bottom, y / S) + (255,))
    mask = Image.new("L", (S, S), 0)
    pad = int(S * 0.04)
    ImageDraw.Draw(mask).rounded_rectangle([pad, pad, S - pad, S - pad], radius=int(S * 0.2), fill=255)
    img.paste(grad, (0, 0), mask)
    d = ImageDraw.Draw(img)
    # Zwei Pfeile: oben nach rechts (weiß), unten nach links (orange)
    small = size <= 24
    th = S * (0.13 if small else 0.10)  # Schaftdicke
    head = S * (0.20 if small else 0.17)
    x0, x1 = S * 0.20, S * 0.80

    def arrow(y, right, color):
        if right:
            d.rectangle([x0, y - th / 2, x1 - head * 0.9, y + th / 2], fill=color)
            d.polygon([(x1, y), (x1 - head * 1.2, y - head), (x1 - head * 1.2, y + head)], fill=color)
        else:
            d.rectangle([x0 + head * 0.9, y - th / 2, x1, y + th / 2], fill=color)
            d.polygon([(x0, y), (x0 + head * 1.2, y - head), (x0 + head * 1.2, y + head)], fill=color)

    arrow(S * 0.36, True, (255, 255, 255, 255))
    arrow(S * 0.64, False, (255, 170, 40, 255))
    return img.resize((size, size), Image.LANCZOS)


sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
imgs = [draw(s) for s in sizes]
imgs[-1].save(f"{out}/fileject.png")
imgs[-1].save(f"{out}/fileject.ico", sizes=[(s, s) for s in sizes], append_images=imgs[:-1])
# Vorschau: alle Größen nebeneinander auf hellem und dunklem Grund
W = sum(sizes) + 10 * len(sizes) + 10
prev = Image.new("RGBA", (W, 2 * 270), (255, 255, 255, 255))
ImageDraw.Draw(prev).rectangle([0, 270, W, 540], fill=(32, 32, 32, 255))
x = 10
for s, im in zip(sizes, imgs):
    prev.paste(im, (x, 10), im)
    prev.paste(im, (x, 280), im)
    x += s + 10
prev.save(f"{out}/vorschau.png")
print("ok")

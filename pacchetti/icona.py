"""Disegna l'icona del progetto: metà chiara, metà scura e un sole d'oro. Serve Pillow."""
from PIL import Image, ImageDraw

S = 1024
ink, paper, gold = (20, 19, 15, 255), (243, 240, 231, 255), (217, 169, 58, 255)
shape = Image.new("L", (S, S), 0)
ImageDraw.Draw(shape).rounded_rectangle((100, 100, 924, 924), 185, fill=255)
face = Image.new("RGBA", (S, S), paper)
d = ImageDraw.Draw(face)
d.rectangle((S // 2, 0, S, S), fill=ink)
d.pieslice((282, 282, 742, 742), 90, 270, fill=ink)
d.pieslice((282, 282, 742, 742), 270, 90, fill=paper)
d.ellipse((432, 432, 592, 592), fill=gold)
icon = Image.new("RGBA", (S, S), (0, 0, 0, 0))
icon.paste(face, mask=shape)
icon.save("pacchetti/icona.icns")
icon.crop((100, 100, 924, 924)).save(
    "pacchetti/icona.ico", sizes=[(n, n) for n in (16, 32, 48, 64, 128, 256)]
)

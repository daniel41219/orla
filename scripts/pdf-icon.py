# Gera src-tauri/icons/pdf.ico, o ícone dos arquivos PDF no Windows. Precisa do Pillow.
from PIL import Image, ImageDraw, ImageFont
def draw(n):
    k = 1024; im = Image.new("RGBA", (k, k)); d = ImageDraw.Draw(im)
    x0, y0, x1, y1, f = 170, 50, 854, 974, 210
    d.rounded_rectangle((x0, y0, x1, y1), 70, fill="#FFFFFF", outline="#1D1D1F", width=26 if n > 32 else 50)
    d.polygon([(x1 - f, y0 - 10), (x1 + 30, y0 - 10), (x1 + 30, y0 + f)], fill=(0, 0, 0, 0))
    d.polygon([(x1 - f, y0), (x1 - f, y0 + f), (x1, y0 + f)], fill="#1D1D1F")
    if n > 32:  # linhas de texto
        for i, w in enumerate((330, 470, 470)):
            d.rounded_rectangle((270, 330 + i * 85, 270 + w, 362 + i * 85), 16, fill="#C9C9CE")
    top = 610 if n > 32 else 470
    d.rounded_rectangle((90, top, 934, top + 270), 70, fill="#D70015")
    font = ImageFont.truetype("C:/Windows/Fonts/seguisb.ttf", 230)
    d.text((512, top + 128), "PDF", font=font, fill="white", anchor="mm")
    return im.resize((n, n), Image.LANCZOS)
sizes = [256, 128, 64, 48, 32, 24, 16]
ims = [draw(n) for n in sizes]
ims[0].save("src-tauri/icons/pdf.ico", sizes=[(n, n) for n in sizes], append_images=ims[1:])
sheet = Image.new("RGB", (560, 270), "#F2F2F4"); x = 5
for im in ims: sheet.paste(im, (x, 5), im); x += im.width + 6
import sys; sheet.save(sys.argv[1])

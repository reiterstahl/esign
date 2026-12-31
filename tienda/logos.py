"""Dibuja los logos de la Microsoft Store con web/eSign-icono.svg. Necesita Pillow y un Chromium.

Uso: python3 tienda/logos.py <programa de Chromium>
"""
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

AQUI = Path(__file__).parent
SVG = (AQUI.parent / "web/eSign-icono.svg").read_text("utf-8")

with tempfile.TemporaryDirectory() as t:
    pagina = Path(t, "icono.html")
    pagina.write_text(f"<!doctype html><style>*{{margin:0}}svg{{display:block;width:1600px;height:1600px}}</style>{SVG}", "utf-8")
    subprocess.run([sys.argv[1], "--headless", "--no-sandbox", "--disable-gpu", "--hide-scrollbars", "--window-size=1600,1600",
                    "--default-background-color=00000000", f"--screenshot={t}/icono.png", pagina.as_uri()], check=True, stderr=subprocess.DEVNULL)
    grande = Image.open(f"{t}/icono.png").convert("RGBA")
simbolo = grande.crop(grande.getbbox())


def icono(lado, aire=0.0):
    """El símbolo centrado. `aire` es la parte que queda libre de cada lado."""
    n = round(lado * (1 - 2 * aire))
    k = n / max(simbolo.size)
    chico = simbolo.resize([max(1, round(m * k)) for m in simbolo.size], Image.LANCZOS)
    i = Image.new("RGBA", (lado, lado))
    i.paste(chico, ((lado - chico.width) // 2, (lado - chico.height) // 2))
    return i


# Windows elige por el nombre: «scale» es para los mosaicos y las listas, «targetsize» para la barra de tareas y el
# Explorador, y «unplated» quiere decir sin un cuadro de color detrás.
logos = AQUI / "logos"
logos.mkdir(exist_ok=True)
for escala in (100, 125, 150, 200, 400):
    for nombre, lado, aire in (("StoreLogo", 50, 0.04), ("Square44x44Logo", 44, 0.02), ("Square150x150Logo", 150, 0.2)):
        icono(round(lado * escala / 100), aire).save(logos / f"{nombre}.scale-{escala}.png", optimize=True)
for lado in (16, 20, 24, 32, 40, 48, 64, 256):
    for placa in ("", "_altform-unplated", "_altform-lightunplated"):
        icono(lado).save(logos / f"Square44x44Logo.targetsize-{lado}{placa}.png", optimize=True)
icono(300, 0.08).save(AQUI / "ficha/icono.png", optimize=True)

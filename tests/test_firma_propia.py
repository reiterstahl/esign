from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import json
import unittest

from PIL import Image, ImageDraw, PngImagePlugin

import firma_propia as fp


def imagen(tamano=(1200, 400), fondo=(255, 255, 255, 0), formato="PNG", trazo=True, **opciones):
    lienzo = Image.new("RGBA", tamano, fondo)
    if trazo:
        ImageDraw.Draw(lienzo).line([(100, 300), (400, 80), (700, 320), (1000, 90)], fill=(20, 30, 120, 255), width=14)
    salida = BytesIO()
    (lienzo.convert("RGB") if formato == "JPEG" else lienzo).save(salida, formato, **opciones)
    return salida.getvalue()


def abrir(png):
    return Image.open(BytesIO(png))


class PruebasImagen(unittest.TestCase):
    def test_png_transparente_se_recorta_y_conserva_la_transparencia(self):
        with abrir(fp.preparar_imagen(imagen())) as limpia:
            self.assertEqual((limpia.format, limpia.mode), ("PNG", "RGBA"))
            self.assertLess(limpia.width, 1200)
            self.assertLess(limpia.height, 400)
            self.assertEqual(limpia.getpixel((0, 0))[3], 0)

    def test_jpg_con_fondo_blanco_queda_transparente(self):
        with abrir(fp.preparar_imagen(imagen(fondo=(255, 255, 255, 255), formato="JPEG", quality=90))) as limpia:
            alfa = limpia.getchannel("A")
            self.assertEqual(alfa.getextrema(), (0, 255))
            self.assertEqual(limpia.getpixel((0, 0))[3], 0)

    def test_no_guarda_los_metadatos_del_archivo(self):
        info = PngImagePlugin.PngInfo()
        info.add_text("Author", "Alguien")
        info.add_text("Location", "9.93,-84.08")
        limpia = fp.preparar_imagen(imagen(pnginfo=info))
        self.assertNotIn(b"Alguien", limpia)
        self.assertNotIn(b"9.93", limpia)
        with abrir(limpia) as abierta:
            self.assertEqual(abierta.text, {})

    def test_rechaza_lo_que_no_sirve(self):
        casos = {
            "chica": imagen((600, 150)),
            "sin trazo": imagen(trazo=False),
            "otro formato": imagen(formato="GIF"),
            "no es imagen": b"%PDF-1.7 esto no es una imagen",
            "trazo diminuto": self._trazo_diminuto(),
        }
        for nombre, contenido in casos.items():
            with self.subTest(nombre), self.assertRaises(fp.ImagenNoValida):
                fp.preparar_imagen(contenido)

    def test_otros_formatos_no_llegan_a_su_lector(self):
        # Un TIFF con extensión .png: Pillow no debe ni intentar leerlo como TIFF.
        from PIL import TiffImagePlugin

        original = TiffImagePlugin.TiffImageFile._open
        abiertos = []
        TiffImagePlugin.TiffImageFile._open = lambda archivo: abiertos.append(archivo) or original(archivo)
        try:
            with self.assertRaises(fp.ImagenNoValida):
                fp.preparar_imagen(imagen(formato="TIFF"))
        finally:
            TiffImagePlugin.TiffImageFile._open = original
        self.assertEqual(abiertos, [])

    def test_rechaza_por_el_encabezado_una_imagen_enorme(self):
        # Solo el encabezado dice 9000 × 9000: no se llega a decodificar.
        with self.assertRaises(fp.ImagenNoValida):
            fp.preparar_imagen(imagen((9000, 9000), trazo=False, compress_level=1))

    def test_achica_las_imagenes_muy_grandes(self):
        with abrir(fp.preparar_imagen(imagen((5000, 1700)))) as limpia:
            self.assertLessEqual(max(limpia.size), fp.LADO_GUARDADO)

    @staticmethod
    def _trazo_diminuto():
        lienzo = Image.new("RGBA", (1200, 400), (255, 255, 255, 0))
        ImageDraw.Draw(lienzo).line([(10, 10), (60, 30)], fill=(0, 0, 0, 255), width=4)
        salida = BytesIO()
        lienzo.save(salida, "PNG")
        return salida.getvalue()


class PruebasAjustesYGuardado(unittest.TestCase):
    def test_los_ajustes_se_acotan(self):
        self.assertEqual(fp.validar_ajustes({"tamano": 3, "horizontal": -1, "vertical": 0.25}),
                         {"distribucion": "arriba", "tamano": 1.0, "horizontal": 0.0, "vertical": 0.25})
        for malo in ({"distribucion": "abajo"}, {"tamano": "1"}, {"horizontal": float("nan")}, []):
            with self.subTest(malo), self.assertRaises(ValueError):
                fp.validar_ajustes(malo)

    def test_guardar_cargar_y_quitar(self):
        with TemporaryDirectory() as carpeta:
            carpeta = Path(carpeta)
            self.assertIsNone(fp.cargar_firma_propia(carpeta))
            firma = fp.FirmaPropia(fp.preparar_imagen(imagen())).con_ajustes({"distribucion": "izquierda", "tamano": 0.8})
            fp.guardar_firma_propia(carpeta, firma)
            self.assertEqual(fp.cargar_firma_propia(carpeta), firma)
            (carpeta / fp.ARCHIVO_AJUSTES).write_text(json.dumps({"version": 2}), encoding="utf-8")
            self.assertIsNone(fp.cargar_firma_propia(carpeta))
            fp.eliminar_firma_propia(carpeta)
            self.assertEqual(list(carpeta.iterdir()), [])

    def test_las_firmas_guardadas_a_2400_px_siguen_cargando(self):
        lienzo = Image.new("RGBA", (2400, 800), (0, 0, 0, 0))
        ImageDraw.Draw(lienzo).line([(50, 700), (2300, 100)], fill=(20, 30, 120, 255), width=20)
        salida = BytesIO()
        lienzo.save(salida, "PNG")
        with TemporaryDirectory() as carpeta:
            carpeta = Path(carpeta)
            fp.guardar_firma_propia(carpeta, fp.FirmaPropia(salida.getvalue()))
            self.assertIsNotNone(fp.cargar_firma_propia(carpeta))

    def test_una_imagen_guardada_que_no_es_png_se_ignora(self):
        with TemporaryDirectory() as carpeta:
            carpeta = Path(carpeta)
            fp.guardar_firma_propia(carpeta, fp.FirmaPropia(fp.preparar_imagen(imagen())))
            (carpeta / fp.ARCHIVO_IMAGEN).write_bytes(imagen(formato="JPEG"))
            self.assertIsNone(fp.cargar_firma_propia(carpeta))


if __name__ == "__main__":
    unittest.main()

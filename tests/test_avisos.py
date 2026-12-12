from datetime import datetime
from io import BytesIO
from hashlib import sha256
import unittest

import pypdfium2 as pdfium
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils.reader import PdfFileReader

import aviso_formas as formas
from aviso_dibujo import DIBUJOS, FORMATOS, Textos, _semilla_persona, dibujar_aviso
from aviso_pdf import CEDULA_MUESTRA, NOMBRE_MUESTRA, ZONA, DatosAviso, Diseno
from firma_propia import FirmaPropia, preparar_imagen
from test_firma_propia import imagen


MOMENTO = datetime(2026, 12, 3, 14, 32, 8, tzinfo=ZONA)


def datos(huella=b"documento", **cambios):
    base = dict(nombre=NOMBRE_MUESTRA, identificacion=CEDULA_MUESTRA, tipo_identificacion="Cédula",
                huella=sha256(huella).digest(), instante=MOMENTO, razon="Estoy aprobando este documento")
    return DatosAviso(**(base | cambios))


class PruebasAvisos(unittest.TestCase):
    def test_cada_diseno_dibuja_sus_tres_formatos_con_texto_seleccionable(self):
        modos = {"tarjeta": datos(), "gaudi": datos(instante=None, solicitud=MOMENTO, razon=None)}
        for estilo in DIBUJOS:
            for formato, (ancho, alto) in FORMATOS.items():
                for modo, valores in modos.items():
                    with self.subTest(estilo=estilo, formato=formato, modo=modo):
                        pdf = dibujar_aviso(Diseno(estilo=estilo, formato=formato, mostrar_razon=True), valores)
                        with pdfium.PdfDocument(pdf) as documento:
                            self.assertEqual(len(documento), 1)
                            pagina = documento[0]
                            self.assertEqual(pagina.get_size(), (ancho, alto))
                            texto = pagina.get_textpage().get_text_range()
                            pagina.close()
                        self.assertIn("Morales", texto)
                        self.assertIn(CEDULA_MUESTRA, texto)

    def test_la_linea_nace_de_la_huella_del_pdf(self):
        uno, otro = sha256(b"uno").digest(), sha256(b"otro").digest()
        self.assertEqual(formas.hilo(uno, 250), formas.hilo(uno, 250))
        self.assertNotEqual(formas.hilo(uno, 250), formas.hilo(otro, 250))

    def test_el_sello_es_igual_en_todas_las_firmas_de_una_persona(self):
        def sello(valores):
            return formas.sello(_semilla_persona(valores, Textos(valores)), 40)

        self.assertEqual(sello(datos(b"uno")), sello(datos(b"otro")))
        self.assertNotEqual(sello(datos()), sello(datos(identificacion="1-1111-1111")))


class PruebasMiFirma(unittest.TestCase):
    def setUp(self):
        self.firma = FirmaPropia(preparar_imagen(imagen()))

    def _pdf(self, formato="estandar", **ajustes):
        return dibujar_aviso(Diseno("mifirma", formato, firma_propia=self.firma.con_ajustes(ajustes)), datos())

    def test_la_imagen_va_en_su_espacio_y_los_datos_los_escribe_esign(self):
        for formato in FORMATOS:
            for distribucion in ("arriba", "izquierda"):
                with self.subTest(formato=formato, distribucion=distribucion):
                    with pdfium.PdfDocument(self._pdf(formato, distribucion=distribucion)) as documento:
                        pagina = documento[0]
                        texto = pagina.get_textpage().get_text_range()
                        tipos = [objeto.type for objeto in pagina.get_objects()]
                        pagina.close()
                    self.assertIn("Morales", texto)
                    self.assertIn(CEDULA_MUESTRA, texto)
                    self.assertEqual(tipos.count(pdfium.raw.FPDF_PAGEOBJ_IMAGE), 1)

    def test_los_ajustes_mueven_la_imagen(self):
        def caja(**ajustes):
            with pdfium.PdfDocument(self._pdf(**ajustes)) as documento:
                pagina = documento[0]
                [objeto] = [o for o in pagina.get_objects() if o.type == pdfium.raw.FPDF_PAGEOBJ_IMAGE]
                limites = objeto.get_bounds()
                pagina.close()
            return limites

        izquierda, derecha = caja(tamano=0.5, horizontal=0), caja(tamano=0.5, horizontal=1)
        self.assertLess(izquierda[0], derecha[0])
        chica, grande = caja(tamano=0.5), caja(tamano=1)
        self.assertLess(chica[2] - chica[0], grande[2] - grande[0])

    def test_la_cuenta_de_la_interfaz_coincide_con_el_pdf(self):
        from aviso_dibujo import ubicar_firma
        from firma_propia import tamano_imagen
        for formato in FORMATOS:
            firma = self.firma.con_ajustes({"distribucion": "izquierda", "tamano": 0.6, "horizontal": 0.2, "vertical": 0.9})
            x, y, ancho, alto = ubicar_firma(formato, firma, tamano_imagen(firma.imagen))
            with pdfium.PdfDocument(dibujar_aviso(Diseno("mifirma", formato, firma_propia=firma), datos())) as documento:
                pagina = documento[0]
                [objeto] = [o for o in pagina.get_objects() if o.type == pdfium.raw.FPDF_PAGEOBJ_IMAGE]
                izquierda, abajo, derecha, arriba = objeto.get_bounds()
                alto_pagina = pagina.get_size()[1]
                pagina.close()
            with self.subTest(formato):
                for esperado, obtenido in ((x, izquierda), (ancho, derecha - izquierda), (y, alto_pagina - arriba), (alto, arriba - abajo)):
                    self.assertAlmostEqual(esperado, obtenido, places=1)

    def test_el_fondo_de_la_vista_previa_no_lleva_la_imagen(self):
        from aviso_dibujo import dibujar_fondo_mi_firma
        for formato in FORMATOS:
            with pdfium.PdfDocument(dibujar_fondo_mi_firma(formato, "arriba", datos())) as documento:
                pagina = documento[0]
                tipos = [objeto.type for objeto in pagina.get_objects()]
                texto = pagina.get_textpage().get_text_range()
                pagina.close()
            self.assertNotIn(pdfium.raw.FPDF_PAGEOBJ_IMAGE, tipos)
            self.assertIn("Morales", texto)

    def test_sin_firma_cargada_el_diseno_no_existe(self):
        with self.assertRaises(ValueError):
            Diseno("mifirma")

    def test_la_imagen_pasa_a_la_apariencia_de_la_firma(self):
        base = BytesIO()
        with pdfium.PdfDocument.new() as nuevo:
            nuevo.new_page(612, 792).close()
            nuevo.save(base)
        escritor = IncrementalPdfFileWriter(BytesIO(base.getvalue()))
        objeto = escritor.import_page_as_xobject(PdfFileReader(BytesIO(self._pdf()))).get_object()
        imagenes = [x.get_object() for x in objeto["/Resources"]["/XObject"].values()]
        self.assertTrue(any(x["/Subtype"] == "/Image" and "/SMask" in x for x in imagenes))


if __name__ == "__main__":
    unittest.main()

from datetime import datetime
from hashlib import sha256
import unittest

import pypdfium2 as pdfium

import aviso_formas as formas
from aviso_dibujo import DIBUJOS, FORMATOS, Textos, _semilla_persona, dibujar_aviso
from aviso_pdf import CEDULA_MUESTRA, NOMBRE_MUESTRA, ZONA, DatosAviso, Diseno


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

if __name__ == "__main__":
    unittest.main()

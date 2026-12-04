from contextlib import closing
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import pypdfium2 as pdfium
from pyhanko.pdf_utils.reader import PdfFileReader

from aviso_pdf import CEDULA_MUESTRA, NOMBRE_MUESTRA, Diseno, Recuadro
from firma_movil import IdentidadMovil, preparar_para_gaudi


class PruebasGaudi(unittest.TestCase):
    def test_cada_solicitud_tiene_un_nombre_unico_y_enlaza_el_aviso_al_panel_de_firmas(self):
        carpeta = Path(self.enterContext(TemporaryDirectory()))
        with pdfium.PdfDocument.new() as pdf:
            pdf.new_page(612, 792).close()
            with closing(pdf[0]) as pagina:
                pagina.set_rotation(90)
            original = BytesIO()
            pdf.save(original)

        identidad = IdentidadMovil(NOMBRE_MUESTRA, CEDULA_MUESTRA, "Cédula")
        recuadro = Recuadro(62, 48, 266, 96)
        nombres = set()
        for compatibilidad in (False, True):
            sesion = preparar_para_gaudi(
                original.getvalue(), 0, recuadro, Diseno(), identidad, carpeta=carpeta,
                compatibilidad_acrobat=compatibilidad,
            )
            nombres.add(sesion.archivo.name)
            pdf = PdfFileReader(BytesIO(sesion.contenido))
            referencia, _ = pdf.find_page_for_modification(0)
            enlace = referencia.get_object()["/Annots"][-1].get_object()
            self.assertEqual(enlace["/Subtype"], "/Link")
            self.assertEqual(list(enlace["/Rect"]), [48, 62, 144, 328])
            self.assertEqual(enlace["/A"]["/S"], "/Named")
            self.assertEqual(enlace["/A"]["/N"], "/ShowHideSignatures")
            self.assertFalse(pdf.embedded_signatures)
        self.assertEqual(len(nombres), 2)

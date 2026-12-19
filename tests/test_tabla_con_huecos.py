"""Acrobat da por alterada una firma si la tabla de objetos del PDF original tenía huecos (ver firmar_pdf.reescribir)."""

from io import BytesIO
import unittest

from pyhanko.pdf_utils import generic
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign.fields import SigFieldSpec, append_signature_field

from firma_movil import preparar_para_gaudi
import firmar_pdf


def pdf_de_prueba(*, con_hueco, raiz=b""):
    """PDF mínimo de una página. Con hueco, la tabla pasa del objeto 3 al 5."""
    contenido = 5 if con_hueco else 4
    objetos = {
        1: b"<< /Type /Catalog /Pages 2 0 R " + raiz + b">>",
        2: b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        3: b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> /Contents %d 0 R >>" % contenido,
        contenido: b"<< /Length 31 >>\nstream\n0.2 0.4 0.8 rg 60 60 99 99 re f\nendstream",
    }
    pdf, posiciones = b"%PDF-1.7\n", {}
    for numero, cuerpo in objetos.items():
        posiciones[numero] = len(pdf)
        pdf += b"%d 0 obj\n" % numero + cuerpo + b"\nendobj\n"
    inicio = len(pdf)
    tramos = [(0, 4), (5, 1)] if con_hueco else [(0, 5)]
    pdf += b"xref\n"
    for primero, cantidad in tramos:
        pdf += b"%d %d\n" % (primero, cantidad)
        for numero in range(primero, primero + cantidad):
            pdf += b"0000000000 65535 f \n" if numero == 0 else b"%010d 00000 n \n" % posiciones[numero]
    return pdf + b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (contenido + 1, inicio)


class PruebasTablaConHuecos(unittest.TestCase):
    def _base(self, contenido):
        """Los bytes sobre los que se agrega la firma."""
        escritor = firmar_pdf._abrir_para_firmar(BytesIO(contenido))
        escritor.prev.stream.seek(0)
        return escritor.prev.stream.read()

    def test_un_pdf_sano_se_firma_sobre_sus_bytes_originales(self):
        original = pdf_de_prueba(con_hueco=False)
        self.assertEqual(self._base(original), original)

    def test_un_pdf_con_huecos_se_reescribe_antes_de_firmar(self):
        original = pdf_de_prueba(con_hueco=True, raiz=b"/Lang (es-CR) ")
        self.assertTrue(firmar_pdf._tabla_con_huecos(PdfFileReader(BytesIO(original))))
        base = self._base(original)
        lector = PdfFileReader(BytesIO(base))
        self.assertFalse(firmar_pdf._tabla_con_huecos(lector))
        self.assertEqual(base.count(b"%%EOF"), 1)
        self.assertEqual(lector.root["/Lang"], "es-CR")
        pagina = lector.root["/Pages"]["/Kids"][0]
        self.assertEqual(pagina["/Contents"].data, b"0.2 0.4 0.8 rg 60 60 99 99 re f")

    def test_no_reescribe_un_pdf_que_ya_tiene_firma_aunque_su_formato_no_se_reconozca(self):
        escritor = IncrementalPdfFileWriter(BytesIO(pdf_de_prueba(con_hueco=True)))
        append_signature_field(escritor, SigFieldSpec("Anterior"))
        campo = escritor.root["/AcroForm"]["/Fields"][0]
        campo["/V"] = escritor.add_object(generic.DictionaryObject({
            generic.pdf_name("/Type"): generic.pdf_name("/Sig"),
            generic.pdf_name("/Contents"): generic.ByteStringObject(b"\x30\x00"),
            generic.pdf_name("/ByteRange"): generic.ArrayObject(generic.NumberObject(0) for _ in range(4)),
        }))
        salida = BytesIO()
        escritor.write(salida)
        self.assertTrue(firmar_pdf._tabla_con_huecos(PdfFileReader(BytesIO(salida.getvalue()))))
        self.assertEqual(self._base(salida.getvalue()), salida.getvalue())
        with self.assertRaisesRegex(ValueError, "ya tiene una firma"):
            preparar_para_gaudi(salida.getvalue(), 0, None, None, None)

    def test_no_reescribe_un_pdf_con_permisos_certificados(self):
        original = pdf_de_prueba(con_hueco=True, raiz=b"/Perms << >> ")
        self.assertEqual(self._base(original), original)


if __name__ == "__main__":
    unittest.main()

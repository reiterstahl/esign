from contextlib import closing
from datetime import datetime, timezone
from io import BytesIO
from os import utime
from pathlib import Path
import re
from tempfile import TemporaryDirectory
from time import time
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import pypdfium2 as pdfium
from pyhanko.pdf_utils import generic
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils.reader import PdfFileReader

from aviso_pdf import CEDULA_MUESTRA, NOMBRE_MUESTRA, Diseno, Recuadro
from firma_movil import IdentidadMovil, limpiar_copias_gaudi, preparar_para_gaudi, verificar_respuesta_gaudi
from pyhanko.sign.validation.status import SignatureCoverageLevel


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

    def test_la_copia_tiene_una_sola_revision_y_la_tabla_de_objetos_sin_huecos(self):
        """Acrobat repara los huecos y después da por alterada la firma de GAUDI."""
        carpeta = Path(self.enterContext(TemporaryDirectory()))
        original = BytesIO()
        with pdfium.PdfDocument.new() as pdf:
            for _ in range(2):
                pdf.new_page(612, 792).close()
            pdf.save(original)
        # Una página con /StructTreeRoot, para comprobar que las etiquetas se conservan o se quitan según la opción.
        escritor = IncrementalPdfFileWriter(BytesIO(original.getvalue()))
        etiquetas = escritor.add_object(generic.DictionaryObject({generic.pdf_name("/Type"): generic.pdf_name("/StructTreeRoot")}))
        escritor.root["/StructTreeRoot"] = etiquetas
        escritor.update_root()
        etiquetado = BytesIO()
        escritor.write(etiquetado)

        for compatibilidad in (False, True):
            with self.subTest(compatibilidad=compatibilidad):
                contenido = preparar_para_gaudi(
                    etiquetado.getvalue(), 1, Recuadro(62, 48, 266, 96), Diseno(),
                    IdentidadMovil(NOMBRE_MUESTRA, CEDULA_MUESTRA, "Cédula"), carpeta=carpeta,
                    compatibilidad_acrobat=compatibilidad,
                ).contenido
                self.assertEqual(contenido.count(b"%%EOF"), 1)
                inicio = int(re.search(rb"startxref\s+(\d+)", contenido)[1])
                tabla, pie = contenido[inicio:].split(b"trailer", 1)
                tramos = re.findall(rb"(?m)^(\d+) (\d+)\s*$", tabla)
                tamano = re.search(rb"/Size (\d+)", pie)[1]
                self.assertEqual(tramos, [(b"0", tamano)])
                self.assertNotIn(b"/Prev", pie)
                raiz = PdfFileReader(BytesIO(contenido)).root
                self.assertEqual("/StructTreeRoot" in raiz, not compatibilidad)

    def test_un_sello_anterior_no_cubre_la_firma_y_uno_posterior_si(self):
        carpeta = Path(self.enterContext(TemporaryDirectory()))
        archivo = carpeta / "respuesta.pdf"
        archivo.write_bytes(b"preparado" + b"respuesta")
        sesion = SimpleNamespace(contenido=b"preparado", identidad=Mock(), indice=0)
        firma = SimpleNamespace(signed_revision=2, signer_cert=object())
        estado_firma = SimpleNamespace(bottom_line=True, timestamp_validity=None)
        instante = datetime(2026, 1, 1, tzinfo=timezone.utc)
        estado_sello = SimpleNamespace(intact=True, valid=True, trusted=True, timestamp=instante,
                                       coverage=SignatureCoverageLevel.ENTIRE_REVISION)
        sello = SimpleNamespace(signed_revision=1)
        pdf = SimpleNamespace(embedded_regular_signatures=[firma], embedded_timestamp_signatures=[sello])
        with (
            patch("firma_movil.PdfFileReader", return_value=pdf),
            patch("firma_movil.DocumentSecurityStore.read_dss"),
            patch("firma_movil.validate_pdf_signature", return_value=estado_firma),
            patch("firma_movil.validate_pdf_timestamp", return_value=estado_sello),
            patch("firma_movil._vista_pagina"),
            patch("firma_movil.ImageChops.difference", return_value=Mock(**{"getbbox.return_value": None})),
        ):
            with self.assertRaisesRegex(ValueError, "que cubra su revisión"):
                verificar_respuesta_gaudi(sesion, archivo, raices=[])
            sello.signed_revision = 3
            respuesta = verificar_respuesta_gaudi(sesion, archivo, raices=[])
        self.assertEqual(respuesta.hora, instante)
        self.assertTrue(respuesta.sello_del_documento)

    def test_solo_limpia_las_solicitudes_vencidas(self):
        carpeta = Path(self.enterContext(TemporaryDirectory()))
        vencidas = [carpeta / "GAUDI" / "firma-vencida1", carpeta / "GAUDI" / "Office" / "firma-vencida2"]
        reciente = carpeta / "GAUDI" / "firma-reciente"
        ajena = carpeta / "GAUDI" / "firma-documentos"
        for ruta in (*vencidas, reciente, ajena):
            ruta.mkdir(parents=True)
            (ruta / "ejemplo.pdf").write_bytes(b"ejemplo")
        anterior = time() - 25 * 60 * 60
        for ruta in (*vencidas, ajena):
            utime(ruta, (anterior, anterior))
        with patch("firma_movil.carpeta_gaudi", return_value=carpeta / "GAUDI"):
            limpiar_copias_gaudi()
        self.assertFalse(any(ruta.exists() for ruta in vencidas))
        self.assertTrue(reciente.is_dir())
        self.assertTrue(ajena.is_dir())

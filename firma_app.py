"""Ventana de eSign. La interfaz está en `web/` y llama a los métodos públicos de `Aplicacion`."""

import argparse
import asyncio
from base64 import b64encode
from contextlib import closing, contextmanager
from dataclasses import asdict
from datetime import datetime
from io import BytesIO
import json
from pathlib import Path
from shutil import copyfile, rmtree
from tempfile import TemporaryDirectory
from threading import Lock
from time import sleep
from uuid import uuid4
import webbrowser
from zipfile import is_zipfile

import pkcs11
from pyhanko.sign.general import SigningError
from pyhanko_certvalidator.errors import (
    ExpiredError, InsufficientRevinfoError, NotYetValidError, PathBuildingError, PathValidationError, RevokedError,
)
import pypdfium2 as pdfium
import webview
from webview.dom import DOMEventHandler

from actualizaciones import automaticas, avance_descarga, guardar_automaticas
from aviso_pdf import (
    CEDULA_MUESTRA, ESTILOS, FONDOS, NOMBRE_MUESTRA, PDFIUM, ZONA, DatosAviso, Diseno, Recuadro, exportar_aviso,
    huella_documento, imagen_aviso, png_de_pdf,
)
from aviso_dibujo import FORMATOS, dibujar_fondo_mi_firma, zona_firma
from aviso_personal import cargar_aviso_personal
from firma_propia import (
    BYTES_MAXIMOS, DISTRIBUCIONES, FirmaPropia, cargar_firma_propia, eliminar_firma_propia, guardar_firma_propia,
    preparar_imagen, tamano_imagen as firma_tamano,
)
from firma_movil import (
    TIPOS_IDENTIFICACION, FirmaMovilPendiente, IdentidadMovil, abrir_agente_gaudi, agente_gaudi_instalado,
    cargar_identidad, entrega_asistida, guardar_identidad, guardar_json, guardar_respuesta_gaudi, iniciar_gaudi,
    limpiar_copias_gaudi, preparar_para_gaudi, verificar_respuesta_gaudi,
)
from firma_office import FILTRO_OFFICE, TIPOS_OFFICE, preparar_office, verificar_office
from firma_visible import RAIZ_NACIONAL, AvisoVisible, TarjetaNoDisponible, datos_certificado, detectar_tarjeta
from firmar_pdf import firmar_con_pkcs11, load_certs_from_pemder, publicar_copia
from plataforma import (
    ES_MACOS, ES_WINDOWS, OFFICE_DISPONIBLE, SISTEMA, abrir_archivo, carpeta_datos, conservar_zona_windows,
    controladores_pkcs11, icono_ventana, leer_zona_windows, mostrar_en_carpeta, preparar_proceso, traer_al_frente,
)


WEB = Path(__file__).with_name("web")
AVISOS = "avisos.json"
VERSION = Path(__file__).with_name("VERSION")
LICENCIA = "https://github.com/reiterstahl/esign/blob/main/LICENSE"
INSTALADOR = "https://github.com/reiterstahl/esign/releases/latest/download/Instalar-eSign.exe"
# En macOS se abre la página del release, que trae el .dmg y las notas para la primera apertura.
DESCARGA_MACOS = "https://github.com/reiterstahl/esign/releases/latest"
# Los mismos sitios que ofrece el instalador de Windows cuando falta el software de Firma Digital.
PORTALES = {
    "tarjeta": "https://edigital.soportefirmadigital.com/sfdj/index?lang=es",
    "gaudi": "https://www.bccr.fi.cr/cr/es/firma-digital/certificados-de-personas-fisicas.html",
}
VALIDADOR = "https://www.centraldirecto.fi.cr/Sitio/FVA_ValidarDocumentoPublico/ValidarDocumentoPublico"
LADO_MAXIMO = 5000  # Píxeles de la imagen de una página.


def _mensaje(error):
    return str(error) or type(error).__name__


class CertificadoNoValidado(ValueError):
    """El certificado de la tarjeta no pasó la validación previa a la firma."""

    def __init__(self, mensaje, *, actualizar_software=False):
        super().__init__(mensaje)
        self.actualizar_software = actualizar_software


def _certificado_no_validado(error):
    """Explica en español por qué pyHanko no validó el certificado de la tarjeta, o None si el error es otro."""
    motivo = error
    while motivo is not None and not isinstance(motivo, (PathBuildingError, PathValidationError)):
        motivo = motivo.__cause__
    if motivo is None:
        return None
    if isinstance(motivo, RevokedError):
        return CertificadoNoValidado("El certificado de la tarjeta está revocado y ya no sirve para firmar.")
    if isinstance(motivo, ExpiredError):
        return CertificadoNoValidado("El certificado de la tarjeta venció.")
    if isinstance(motivo, NotYetValidError):
        return CertificadoNoValidado("El certificado de la tarjeta todavía no es válido. Revisá la fecha y la hora del equipo.")
    if isinstance(motivo, InsufficientRevinfoError):
        return CertificadoNoValidado("No se pudo comprobar la vigencia del certificado. Revisá la conexión a internet y volvé a intentar.")
    # Sin la cadena completa del certificado: suele pasar con controladores viejos de la tarjeta.
    return CertificadoNoValidado(
        "No se pudo validar el certificado de la tarjeta. Suele pasar cuando el software de Firma Digital está "
        "desactualizado: instalá la versión más reciente desde Soporte Firma Digital, reiniciá el equipo y volvé a "
        "intentar.", actualizar_software=True)


def _respuesta_error(error):
    motivo = error
    while motivo is not None:
        if isinstance(motivo, TarjetaNoDisponible):
            return {"error": str(motivo), "revisarTarjeta": True}
        if isinstance(motivo, CertificadoNoValidado):
            return {"error": str(motivo), "actualizarSoftware": motivo.actualizar_software}
        if isinstance(motivo, pkcs11.PinIncorrect):
            return {"error": "El PIN es incorrecto. Revisalo antes de volver a intentar.", "pinIncorrecto": True}
        if isinstance(motivo, (pkcs11.PinInvalid, pkcs11.PinLenRange)):
            return {"error": "La tarjeta no acepta el formato del PIN.", "pinIncorrecto": True}
        if isinstance(motivo, pkcs11.PinLocked):
            return {"error": "El PIN de la tarjeta está bloqueado."}
        if isinstance(motivo, pkcs11.PinExpired):
            return {"error": "El PIN de la tarjeta venció."}
        if isinstance(motivo, pkcs11.PKCS11Error):
            return {"error": "Se perdió la comunicación con la tarjeta. Revisá el lector y volvé a detectarla.",
                    "revisarTarjeta": True}
        motivo = motivo.__cause__
    return {"error": _mensaje(error)}


def _png(contenido):
    return "data:image/png;base64," + b64encode(contenido).decode("ascii")


def _ruta_libre(ruta):
    """Agrega un número cuando ya existe un archivo con ese nombre."""
    candidata, numero = ruta, 2
    while candidata.exists():
        candidata = ruta.with_name(f"{ruta.stem}-{numero}{ruta.suffix}")
        numero += 1
    return candidata


def _responder(metodo):
    """Entrega a la interfaz los errores como texto, sin el PIN ni la traza."""
    def envoltura(self, *args):
        try:
            return metodo(self, *args) or {}
        except Exception as error:
            return _respuesta_error(error)
    envoltura.__name__ = metodo.__name__
    return envoltura


class Aplicacion:
    """pywebview publica los métodos sin guion bajo y llama a cada uno en su propio hilo."""

    def __init__(self, modulo=None, archivo=None, *, version=None, comprobar_actualizaciones=None, buzon=None,
                 reinicio=None):
        self._modulo = modulo
        self._archivo_inicial = archivo
        self._buzon = buzon
        self._ventana = None
        self._documento = None
        self._contenido = None
        self._origen = None
        self._archivos = {}
        self._copias_lote = {}
        self._destino = None
        self._copia = None
        self._identidad = cargar_identidad()
        self._aviso_personal = cargar_aviso_personal(carpeta_datos() / "aviso-personal.json")
        self._firma_propia = cargar_firma_propia(carpeta_datos())
        self._borrador_firma = None
        self._cerrojo_firma = Lock()
        self._version = version or VERSION.read_text(encoding="utf-8").strip()
        self._comprobar_actualizaciones = comprobar_actualizaciones
        self._reinicio = reinicio
        self._tarjeta = None
        self._cerrojo_tarjeta = Lock()
        self._sesion = None
        self._office_origen = None
        self._office_sesion = None
        self._office_copia = None
        self._ocupado = Lock()

    # Documento

    def _abrir(self, ruta):
        contenido = ruta.read_bytes()
        with PDFIUM:
            nuevo = pdfium.PdfDocument(contenido)
            try:
                if nuevo.get_formtype() == pdfium.raw.FORMTYPE_ACRO_FORM:
                    nuevo.init_forms()
                paginas = [nuevo.get_page_size(i) for i in range(len(nuevo))]
                if not paginas:
                    raise ValueError("El documento no tiene páginas.")
            except Exception:
                nuevo.close()
                raise
            if self._documento is not None:
                self._documento.close()
            self._documento = nuevo
        self._contenido = contenido
        return [{"ancho": ancho, "alto": alto} for ancho, alto in paginas]

    def _abrir_original(self, clave):
        if self._sesion is not None:
            raise ValueError("Terminá o cancelá la solicitud de GAUDI antes de cambiar de PDF.")
        ruta = self._archivos[clave]
        paginas = self._abrir(ruta)
        with PDFIUM:
            etiquetado = bool(pdfium.raw.FPDFCatalog_IsTagged(self._documento.raw))
        self._origen, self._copia, self._sesion, self._destino = ruta, None, None, None
        self._ventana.set_title(f"eSign · {ruta.name}")
        return {"documento": {"id": clave, "nombre": ruta.name, "paginas": paginas, "etiquetado": etiquetado,
                              "huella": huella_documento(self._contenido).hex()}}

    def _agregar_pdfs(self, rutas):
        if self._sesion is not None:
            raise ValueError("Terminá o cancelá la solicitud de GAUDI antes de agregar PDFs.")
        if isinstance(rutas, (str, Path)):
            rutas = [rutas]
        actuales = {ruta: clave for clave, ruta in self._archivos.items()}
        documentos = {}
        for ruta in rutas:
            archivo = Path(ruta).resolve()
            if archivo.suffix.lower() != ".pdf" or not archivo.is_file():
                continue
            clave = actuales.setdefault(archivo, uuid4().hex)
            self._archivos[clave] = archivo
            documentos[clave] = {"id": clave, "nombre": archivo.name, "carpeta": str(archivo.parent)}
        if not documentos:
            raise ValueError("Elegí al menos un archivo PDF.")
        error = None
        for clave, documento in documentos.items():
            try:
                return {"documentos": list(documentos.values()), **self._abrir_original(clave)}
            except (OSError, ValueError, pdfium.PdfiumError) as motivo:
                error = f"{documento['nombre']}: {_mensaje(motivo)}"
        raise ValueError(error)

    @_responder
    def iniciar(self):
        limpiar_copias_gaudi()
        estado = {"identidad": self._identidad and asdict(self._identidad), "tipos": TIPOS_IDENTIFICACION,
                  "preferencias": self._preferencias(), "version": self._version,
                  "actualizacionesAutomaticas": automaticas(),
                  "puedeActualizar": self._comprobar_actualizaciones is not None,
                  "puedeReiniciar": self._reinicio is not None, "office": OFFICE_DISPONIBLE,
                  "sistema": SISTEMA, "requisitos": self._requisitos()}
        if self._aviso_personal:
            estado["avisoPersonal"] = self._aviso_personal.nombre
        estado["miFirma"] = self._firma_propia is not None
        estado["explicarRedLocal"] = ES_MACOS and not self._aviso_visto("redLocal")
        iniciales = [self._archivo_inicial] if self._archivo_inicial is not None else []
        self._archivo_inicial = None
        if self._buzon is not None:
            # Los PDF que otros arranques mandaron mientras la ventana cargaba se abren junto con el inicial.
            iniciales += self._buzon.pendientes()
            self._buzon.entregar_a(self._recibir)
        if iniciales:
            try:
                with self._operacion():
                    estado |= self._agregar_pdfs(iniciales)
            except (OSError, ValueError, pdfium.PdfiumError) as error:
                estado["aviso"] = _mensaje(error)
        return estado

    def _ocupada(self):
        return self._ocupado.locked() or self._sesion is not None

    def _recibir(self, rutas):
        """PDF que llegan desde el Explorador con eSign abierto. Esperan si hay una firma en curso."""
        traer_al_frente()
        if not rutas:
            return
        while True:
            while self._ocupada():
                sleep(0.5)
            try:
                with self._operacion():
                    respuesta = self._agregar_pdfs(rutas)
            except (OSError, ValueError, pdfium.PdfiumError) as error:
                if self._ocupada():
                    continue
                respuesta = {"error": _mensaje(error)}
            break
        self._avisar("abierto", respuesta)

    @_responder
    def elegir_pdf(self):
        rutas = self._ventana.create_file_dialog(
            webview.FileDialog.OPEN, directory=str(self._origen.parent) if self._origen else "",
            allow_multiple=True, file_types=("Documentos PDF (*.pdf)",),
        )
        if rutas:
            with self._operacion():
                return self._agregar_pdfs(rutas)

    @_responder
    def activar_pdf(self, clave):
        with self._operacion():
            return self._abrir_original(clave)

    @_responder
    def nuevo(self):
        with self._operacion():
            if self._sesion is not None:
                raise ValueError("Terminá o cancelá la solicitud de GAUDI antes de empezar de nuevo.")
            with PDFIUM:
                if self._documento is not None:
                    self._documento.close()
                self._documento = None
            self._origen = self._copia = self._destino = self._contenido = None
            self._archivos.clear()
            self._copias_lote.clear()
            self._ventana.set_title("eSign")

    @_responder
    def salir(self):
        # El evento closing también comprueba el cerrojo antes de cerrar.
        self._ventana.destroy()

    def _soltar(self, evento):
        archivos = evento.get("dataTransfer", {}).get("files", [])
        rutas = [a["pywebviewFullPath"] for a in archivos if a.get("pywebviewFullPath")]
        if not rutas:
            return
        try:
            with self._operacion():
                respuesta = self._agregar_pdfs(rutas)
        except (OSError, ValueError, pdfium.PdfiumError) as error:
            respuesta = {"error": _mensaje(error)}
        self._avisar("abierto", respuesta)

    @_responder
    def pagina(self, indice, escala):
        with PDFIUM, closing(self._documento[indice]) as pagina:
            escala = min(escala, LADO_MAXIMO / max(pagina.get_size()))
            with closing(pagina.render(scale=escala)) as mapa:
                salida = BytesIO()
                mapa.to_pil().save(salida, "PNG", compress_level=1)
        return {"imagen": _png(salida.getvalue())}

    # Aviso

    def _datos_vista(self, opciones, muestra=False):
        persona = opciones.get("persona") or {}
        movil = opciones.get("modo") == "gaudi"
        momento = datetime.now(ZONA).replace(second=0, microsecond=0)
        return DatosAviso(
            (persona.get("nombre") or "").strip() or NOMBRE_MUESTRA,
            (persona.get("identificacion") or "").strip() or CEDULA_MUESTRA,
            persona.get("tipo") or "Cédula",
            huella_documento(self._contenido or b""),
            None if movil else momento,
            opciones.get("razon") or None,
            muestra=muestra,
            solicitud=momento if movil else None,
        )

    def _diseno(self, opciones):
        mostrar_razon = bool(opciones.get("mostrarRazon")) and opciones.get("modo") != "gaudi"
        estilo = opciones["estilo"]
        aviso = self._aviso_personal if estilo == "personalizado" else None
        firma = self._firma_propia if estilo == "mifirma" else None
        return Diseno(estilo, opciones["formato"], opciones["fondo"], mostrar_razon, aviso, firma)

    def _ubicacion(self, opciones):
        indice = int(opciones["pagina"])
        with PDFIUM:
            tamano = self._documento.get_page_size(indice)
        return indice, self._recuadro(opciones, tamano)

    @staticmethod
    def _recuadro(opciones, tamano):
        return Recuadro.ubicar(
            opciones["formato"], float(opciones["x"]), float(opciones["y"]), float(opciones["escala"]), tamano,
        )

    @_responder
    def aviso(self, opciones, escala):
        return {"imagen": _png(imagen_aviso(self._diseno(opciones), self._datos_vista(opciones), min(escala, 12)))}

    # Avisos que se muestran una sola vez

    @staticmethod
    def _aviso_visto(clave):
        try:
            return json.loads((carpeta_datos() / AVISOS).read_text(encoding="utf-8")).get(clave) is True
        except (OSError, ValueError, AttributeError):
            return False

    @_responder
    def marcar_red_local_explicada(self):
        try:
            vistos = json.loads((carpeta_datos() / AVISOS).read_text(encoding="utf-8"))
        except (OSError, ValueError):
            vistos = {}
        guardar_json(carpeta_datos() / AVISOS, {**(vistos if isinstance(vistos, dict) else {}), "redLocal": True})

    # Mi firma

    def _fondos_mi_firma(self, distribucion, opciones, escala):
        """Vistas previas con los datos y el espacio de la firma. La imagen la pone la interfaz encima."""
        datos = self._datos_vista(opciones)
        escala = min(float(escala), 8)
        fondos, zonas = {}, {}
        for formato in ("estandar", "franja", "cuadro"):
            fondos[formato] = _png(png_de_pdf(dibujar_fondo_mi_firma(formato, distribucion, datos), escala))
            zonas[formato] = zona_firma(formato, distribucion)[1]
        return {"fondos": fondos, "zonas": zonas, "formatos": FORMATOS}

    def _vista_mi_firma(self, opciones, escala):
        firma = self._borrador_firma
        ancho, alto = firma_tamano(firma.imagen)
        return {"ajustes": firma.ajustes(), "imagen": _png(firma.imagen), "proporcion": [ancho, alto],
                **self._fondos_mi_firma(firma.distribucion, opciones, escala)}

    @_responder
    def editar_mi_firma(self, opciones, escala):
        with self._cerrojo_firma:
            self._borrador_firma = self._firma_propia
            if self._borrador_firma is None:
                return {"ajustes": None}
            return self._vista_mi_firma(opciones, escala)

    @_responder
    def cargar_imagen_firma(self, ajustes, opciones, escala):
        with self._cerrojo_firma:
            rutas = self._ventana.create_file_dialog(
                webview.FileDialog.OPEN, file_types=("Imágenes PNG o JPG (*.png;*.jpg;*.jpeg)",),
            )
            if not rutas:
                return None
            with Path(rutas if isinstance(rutas, str) else rutas[0]).open("rb") as archivo:
                contenido = archivo.read(BYTES_MAXIMOS + 1)
            self._borrador_firma = FirmaPropia(preparar_imagen(contenido)).con_ajustes(ajustes or {})
            return self._vista_mi_firma(opciones, escala)

    @_responder
    def fondos_mi_firma(self, distribucion, opciones, escala):
        if distribucion not in DISTRIBUCIONES:
            raise ValueError("Distribución inválida.")
        return self._fondos_mi_firma(distribucion, opciones, escala)

    @_responder
    def guardar_mi_firma(self, ajustes):
        with self._cerrojo_firma:
            if self._borrador_firma is None:
                raise ValueError("Elegí primero la imagen de tu firma.")
            self._borrador_firma = self._borrador_firma.con_ajustes(ajustes)
            guardar_firma_propia(carpeta_datos(), self._borrador_firma)
            self._firma_propia = self._borrador_firma
            return {"guardada": True}

    @_responder
    def quitar_mi_firma(self):
        with self._cerrojo_firma:
            eliminar_firma_propia(carpeta_datos())
            self._firma_propia = self._borrador_firma = None
            return {"quitada": True}

    @_responder
    def exportar_muestra(self, opciones):
        rutas = self._ventana.create_file_dialog(
            webview.FileDialog.SAVE, directory=str(self._origen.parent),
            save_filename=_ruta_libre(self._origen.with_name(f"{self._origen.stem}-vista-previa.pdf")).name,
            file_types=("Documentos PDF (*.pdf)",),
        )
        if not rutas:
            return None
        destino = self._ruta_dialogo(rutas)
        indice, recuadro = self._ubicacion(opciones)
        exportar_aviso(self._contenido, destino, indice, recuadro, self._diseno(opciones),
                       self._datos_vista(opciones, muestra=True), zona_windows=leer_zona_windows(self._origen))
        return {"archivo": destino.name}

    @staticmethod
    def _ruta_dialogo(rutas):
        ruta = Path(rutas if isinstance(rutas, str) else rutas[0])
        ruta = ruta if ruta.suffix.lower() == ".pdf" else ruta.with_name(ruta.name + ".pdf")
        if ruta.exists():
            raise ValueError("Elegí un nombre de archivo que no exista.")
        return ruta

    # Tarjeta

    def _leer_tarjeta(self):
        try:
            return detectar_tarjeta(self._modulo)
        except TarjetaNoDisponible:
            # Dale tiempo al lector para terminar de reconocer la tarjeta, antes de usar el PIN.
            sleep(0.35)
            return detectar_tarjeta(self._modulo)

    @_responder
    def buscar_tarjeta(self):
        if self._ocupado.locked():
            raise ValueError("Esperá a que termine la operación actual.")
        with self._cerrojo_tarjeta:
            self._tarjeta = None
            tarjeta = self._leer_tarjeta()
            datos = datos_certificado(tarjeta.configuracion.signing_certificate)
            self._tarjeta = tarjeta
        identidad = IdentidadMovil(datos.nombre, datos.identificacion, datos.tipo_identificacion)
        if self._identidad is None:
            self._identidad = identidad
        return {"identidad": asdict(identidad), "emisor": datos.cadena[-1]}

    def _firmar_con_tarjeta(self, contenido, destino, razon, pin, raices, *, aviso, avance, origen):
        if self._tarjeta is None:
            raise TarjetaNoDisponible("Volvé a detectar la tarjeta antes de firmar.")
        tarjeta = self._leer_tarjeta()
        anterior = self._tarjeta.configuracion.signing_certificate
        if tarjeta.configuracion.signing_certificate.dump() != anterior.dump():
            raise TarjetaNoDisponible("La tarjeta cambió. Volvé a detectarla y revisá los datos del certificado.")
        try:
            asyncio.run(firmar_con_pkcs11(contenido, destino, razon, tarjeta.configuracion, pin, raices, aviso=aviso,
                                         avance=avance, token=tarjeta.token, zona_windows=leer_zona_windows(origen)))
        except SigningError as error:
            if (explicacion := _certificado_no_validado(error)) is not None:
                raise explicacion from error
            raise

    @_responder
    def proponer_destino(self):
        self._destino = _ruta_libre(self._origen.with_name(f"{self._origen.stem}-firmado.pdf"))
        return {"archivo": self._destino.name, "carpeta": str(self._destino.parent)}

    @_responder
    def cambiar_destino(self):
        rutas = self._ventana.create_file_dialog(
            webview.FileDialog.SAVE, directory=str(self._destino.parent), save_filename=self._destino.name,
            file_types=("Documentos PDF (*.pdf)",),
        )
        if not rutas:
            return None
        self._destino = self._ruta_dialogo(rutas)
        return {"archivo": self._destino.name, "carpeta": str(self._destino.parent)}

    @_responder
    def firmar(self, opciones, pin):
        if not pin:
            raise ValueError("Ingresá el PIN de la tarjeta.")
        with self._operacion(), self._cerrojo_tarjeta:
            indice, recuadro = self._ubicacion(opciones)
            raices = list(load_certs_from_pemder([RAIZ_NACIONAL]))
            self._firmar_con_tarjeta(
                self._contenido, self._destino, opciones.get("razon") or None, pin, raices,
                aviso=AvisoVisible(indice, recuadro, self._diseno(opciones)),
                avance=lambda paso: self._avisar("avance", paso),
                origen=self._origen,
            )
            return self._mostrar_copia(self._destino)

    @_responder
    def firmar_lote(self, documentos, pin):
        if not pin:
            raise ValueError("Ingresá el PIN de la tarjeta.")
        with self._operacion(), self._cerrojo_tarjeta:
            raices = list(load_certs_from_pemder([RAIZ_NACIONAL]))
            resultados = []
            for documento in documentos:
                clave = documento["id"]
                try:
                    origen = self._archivos[clave]
                    opciones = documento["aviso"]
                    contenido = origen.read_bytes()
                    if huella_documento(contenido).hex() != opciones["huella"]:
                        raise ValueError("El PDF cambió desde que guardaste el aviso. Abrilo y revisá la posición otra vez.")
                    indice = int(opciones["pagina"])
                    with PDFIUM, pdfium.PdfDocument(contenido) as pdf:
                        recuadro = self._recuadro(opciones, pdf.get_page_size(indice))
                    destino = _ruta_libre(origen.with_name(f"{origen.stem}-firmado.pdf"))
                    self._avisar("avance-lote", {"id": clave, "paso": "firma"})
                    self._firmar_con_tarjeta(
                        contenido, destino, opciones.get("razon") or None, pin, raices,
                        aviso=AvisoVisible(indice, recuadro, self._diseno(opciones | {"modo": "tarjeta"})),
                        avance=lambda paso: self._avisar("avance-lote", {"id": clave, "paso": paso}),
                        origen=origen,
                    )
                except Exception as error:
                    return {"resultados": resultados, "fallo": clave, **_respuesta_error(error)}
                self._copias_lote[clave] = destino
                resultados.append({"id": clave, "archivo": destino.name, "carpeta": str(destino.parent)})
            return {"resultados": resultados}

    def _mostrar_copia(self, ruta):
        self._copia = ruta
        resultado = {"archivo": ruta.name, "carpeta": str(ruta.parent)}
        try:
            self._abrir(ruta)  # Desde acá la página se dibuja con el archivo firmado.
            resultado["visible"] = True
        except (OSError, ValueError, pdfium.PdfiumError):
            pass  # La copia ya está guardada. Se conserva la vista anterior.
        return resultado

    # GAUDI

    @_responder
    def abrir_gaudi(self):
        return {"abierta": abrir_agente_gaudi()}

    @staticmethod
    def _identidad_para_firmar(persona):
        identidad = IdentidadMovil(
            " ".join(persona["nombre"].split()), persona["identificacion"].strip(), persona["tipo"],
        )
        if not identidad.nombre or not identidad.identificacion or identidad.tipo not in TIPOS_IDENTIFICACION:
            raise ValueError("Ingresá el nombre y la identificación del certificado.")
        return identidad

    @_responder
    def preparar_gaudi(self, opciones):
        identidad = self._identidad_para_firmar(opciones["persona"])
        with self._operacion():
            if self._sesion is not None:
                raise ValueError("Terminá o cancelá la solicitud de GAUDI que ya está abierta.")
            if self._office_sesion is not None:
                raise ValueError("Terminá o cancelá la solicitud de Office antes de enviar este PDF.")
            if opciones.get("huella") and huella_documento(self._contenido).hex() != opciones["huella"]:
                raise ValueError("El PDF cambió desde que guardaste el aviso. Revisá la posición otra vez.")
            indice, recuadro = self._ubicacion(opciones)
            self._sesion = preparar_para_gaudi(
                self._contenido, indice, recuadro, self._diseno(opciones), identidad, origen=self._origen,
                compatibilidad_acrobat=bool(opciones.get("compatibilidadAcrobat")),
            )
            return self._enviar_gaudi()

    def _enviar_gaudi(self):
        archivo = self._sesion.archivo
        return {"abierta": iniciar_gaudi(archivo), "ruta": str(archivo), "archivo": archivo.name,
                "carpeta": str(archivo.parent), "asistida": entrega_asistida()}

    @_responder
    def mostrar_copia_gaudi(self):
        if self._sesion is None:
            raise ValueError("No hay una copia preparada para GAUDI.")
        mostrar_en_carpeta(self._sesion.archivo)

    @_responder
    def reenviar_gaudi(self):
        with self._operacion():
            resultado = self._comprobar_gaudi()
            return self._enviar_gaudi() if resultado.get("pendiente") else resultado

    def _verificar_gaudi(self, archivo, *, esperar_escritura=False):
        return verificar_respuesta_gaudi(
            self._sesion, archivo, esperar_escritura=esperar_escritura,
            al_comprobar=lambda: self._avisar("comprobando-gaudi", None),
        )

    def _guardar_gaudi(self, respuesta):
        sesion = self._sesion
        destino = _ruta_libre(sesion.origen.with_name(f"{sesion.origen.stem}-firmado-gaudi.pdf"))
        guardar_respuesta_gaudi(respuesta.contenido, destino, sesion.zona_windows)
        for clave, ruta in self._archivos.items():
            if ruta == sesion.origen:
                self._copias_lote[clave] = destino
                break
        self._identidad, self._sesion = sesion.identidad, None
        rmtree(sesion.archivo.parent, ignore_errors=True)
        resultado = self._mostrar_copia(destino)
        resultado["sello"] = "Sello de tiempo del documento" if respuesta.sello_del_documento else "Hora oficial de la firma"
        resultado["hora_sello"] = respuesta.hora.strftime("%d/%m/%Y %H:%M:%S") + " · Costa Rica"
        notas = []
        if sesion.conserva_etiquetas:
            notas.append("Si Acrobat marca un cambio en el sello de tiempo, volvé a firmar con la opción de compatibilidad.")
        try:
            guardar_identidad(sesion.identidad)
        except OSError:
            notas.append("No se pudo guardar tu nombre para la próxima firma.")
        if notas:
            resultado["nota"] = " ".join(notas)
        return resultado

    @_responder
    def comprobar_gaudi(self):
        with self._operacion():
            return self._comprobar_gaudi()

    def _comprobar_gaudi(self):
        sesion = self._sesion
        if sesion is None:
            raise ValueError("Prepará una copia para GAUDI antes de comprobar la firma.")
        # GAUDI puede devolver la firma con otro nombre en la carpeta de esta solicitud.
        candidatos = [sesion.archivo, *sorted(
            ruta for ruta in sesion.archivo.parent.iterdir()
            if ruta != sesion.archivo and ruta.suffix.lower() == ".pdf"
        )]
        error = None
        for archivo in candidatos:
            try:
                if archivo.stat().st_size <= len(sesion.contenido):
                    continue
                respuesta = self._verificar_gaudi(archivo, esperar_escritura=True)
            except (FirmaMovilPendiente, FileNotFoundError, PermissionError, IsADirectoryError):
                continue
            except ValueError as motivo:
                error = error or motivo
            else:
                return self._guardar_gaudi(respuesta)
        if error is not None:
            raise error
        return {"pendiente": "Todavía no aparece la copia firmada. Si GAUDI la guardó en otra carpeta, elegí el archivo firmado."}

    @_responder
    def elegir_gaudi(self):
        with self._operacion():
            if self._sesion is None:
                raise ValueError("Prepará una copia para GAUDI antes de elegir el archivo firmado.")
            rutas = self._ventana.create_file_dialog(
                webview.FileDialog.OPEN, directory=str(self._sesion.archivo.parent), file_types=("Documentos PDF (*.pdf)",),
            )
            return self._guardar_gaudi(self._verificar_gaudi(Path(rutas[0]))) if rutas else None

    @_responder
    def cancelar_gaudi(self):
        with self._operacion():
            self._sesion = None

    # Office

    @_responder
    def elegir_office(self):
        if not OFFICE_DISPONIBLE:
            raise ValueError("La firma de documentos de Office todavía no está disponible en este sistema.")
        with self._operacion():
            if self._office_sesion is not None:
                raise ValueError("Terminá o cancelá la solicitud de Office antes de elegir otro documento.")
            referencia = self._office_origen or self._origen
            rutas = self._ventana.create_file_dialog(webview.FileDialog.OPEN, directory=str(referencia.parent) if referencia else "",
                                                    file_types=FILTRO_OFFICE)
            if rutas:
                ruta = Path(rutas if isinstance(rutas, str) else rutas[0]).resolve()
                if ruta.suffix.lower() not in TIPOS_OFFICE or not ruta.is_file():
                    raise ValueError("Elegí un archivo .docx, .xlsx o .pptx.")
                self._office_origen, self._office_copia = ruta, None
                return {"archivo": ruta.name, "carpeta": str(ruta.parent)}

    @_responder
    def enviar_office(self, persona):
        identidad = self._identidad_para_firmar(persona)
        with self._operacion():
            if self._office_origen is None:
                raise ValueError("Elegí el documento de Office que querés firmar.")
            if self._office_sesion is not None or self._sesion is not None:
                raise ValueError("Terminá o cancelá la solicitud pendiente de GAUDI.")
            sesion = preparar_office(self._office_origen, identidad)
            self._office_sesion = sesion
            return {"abierta": iniciar_gaudi(sesion.archivo), "archivo": sesion.archivo.name,
                    "carpeta": str(sesion.archivo.parent)}

    def _sesion_office_activa(self):
        if self._office_sesion is None:
            raise ValueError("Enviá el documento a GAUDI antes de comprobar la firma.")
        return self._office_sesion

    def _guardar_office(self, archivo, *, esperar_escritura=False):
        sesion = self._sesion_office_activa()
        sufijo = sesion.origen.suffix
        if archivo.suffix.lower() != sufijo.lower():
            raise ValueError(f"Elegí la copia firmada en formato {sufijo}.")
        with TemporaryDirectory(prefix=".office-", dir=sesion.origen.parent) as carpeta:
            copia = Path(carpeta) / ("resultado" + sufijo)
            copyfile(archivo, copia)
            if esperar_escritura and not is_zipfile(copia):
                raise FirmaMovilPendiente("GAUDI todavía está guardando el documento.")
            verificar_office(sesion, copia)
            conservar_zona_windows(copia, sesion.zona_windows)
            destino = _ruta_libre(sesion.origen.with_name(f"{sesion.origen.stem}-firmado{sufijo}"))
            publicar_copia(copia, destino)
        self._office_copia, self._office_sesion, self._identidad = destino, None, sesion.identidad
        rmtree(sesion.archivo.parent, ignore_errors=True)
        resultado = {"archivo": destino.name, "carpeta": str(destino.parent), "identidad": asdict(sesion.identidad)}
        try:
            guardar_identidad(sesion.identidad)
        except OSError:
            resultado["nota"] = "No se pudo guardar tu identidad para la próxima firma."
        return resultado

    @_responder
    def comprobar_office(self):
        with self._operacion():
            sesion = self._sesion_office_activa()
            carpeta = sesion.archivo.parent
            candidatos = [sesion.archivo, *sorted(ruta for ruta in carpeta.iterdir()
                          if ruta != sesion.archivo and ruta.suffix.lower() == sesion.archivo.suffix.lower())]
            error = None
            for archivo in candidatos:
                try:
                    estado = archivo.stat()
                    if archivo == sesion.archivo and (estado.st_size, estado.st_mtime_ns) == sesion.estado_archivo:
                        continue
                    return self._guardar_office(archivo, esperar_escritura=True)
                except (FirmaMovilPendiente, FileNotFoundError, PermissionError, IsADirectoryError):
                    continue
                except ValueError as motivo:
                    error = error or motivo
            if error:
                raise error
            return {"pendiente": "Esperando la copia de GAUDI. Si la guardaste en otro lugar, podés elegirla."}

    @_responder
    def elegir_office_firmado(self):
        with self._operacion():
            sesion = self._sesion_office_activa()
            rutas = self._ventana.create_file_dialog(webview.FileDialog.OPEN, directory=str(sesion.archivo.parent),
                                                    file_types=FILTRO_OFFICE)
            if rutas:
                return self._guardar_office(Path(rutas if isinstance(rutas, str) else rutas[0]))

    @_responder
    def cancelar_office(self):
        with self._operacion():
            self._office_sesion = None

    @_responder
    def abrir_office_firmado(self):
        self._abrir_archivo(self._office_copia)

    # Sistema

    @_responder
    def mostrar_en_carpeta(self):
        mostrar_en_carpeta(self._copia)

    @_responder
    def abrir_copia(self):
        self._abrir_archivo(self._copia)

    @_responder
    def abrir_copia_lote(self, clave):
        self._abrir_archivo(self._copias_lote[clave])

    @staticmethod
    def _abrir_archivo(ruta):
        abrir_archivo(ruta)

    @_responder
    def abrir_validador(self):
        webbrowser.open(VALIDADOR)

    @_responder
    def abrir_licencia(self):
        webbrowser.open(LICENCIA)

    @_responder
    def abrir_instalador(self):
        webbrowser.open(DESCARGA_MACOS if ES_MACOS else INSTALADOR)

    @_responder
    def abrir_portal(self, tipo):
        webbrowser.open(PORTALES[tipo])

    @staticmethod
    def _requisitos():
        """En macOS, qué software oficial está instalado. En Windows lo revisa el instalador."""
        if not ES_MACOS:
            return None
        return {"tarjeta": any(ruta.is_file() for ruta in controladores_pkcs11()), "gaudi": agente_gaudi_instalado()}

    @_responder
    def buscar_actualizaciones(self, descargar=False):
        # «Descargar e instalar» lo pide la persona: descarga aunque las automáticas estén desactivadas.
        estado = self._comprobar_actualizaciones(bool(descargar)) if self._comprobar_actualizaciones else "sin_canal"
        return {"estado": estado, "puedeReiniciar": self._reinicio is not None}

    @_responder
    def reiniciar_para_actualizar(self):
        if self._reinicio is None or self._reinicio.pendiente()[1] is None:
            raise ValueError("No hay una actualización descargada. Buscá de nuevo.")
        if self._ocupado.locked():
            raise ValueError("Esperá a que termine la operación actual.")
        # Al cerrarse la ventana, inicio_firma pide a Velopack instalar la versión descargada y volver a abrir eSign.
        self._reinicio.pedido = True
        self._ventana.destroy()

    @_responder
    def avance_actualizacion(self):
        return {"porcentaje": avance_descarga() if self._comprobar_actualizaciones else None}

    @_responder
    def configurar_actualizaciones(self, habilitadas):
        guardar_automaticas(habilitadas)

    def _preferencias(self):
        try:
            valores = json.loads((carpeta_datos() / "preferencias.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return {}
        estilos = (*ESTILOS, *(("personalizado",) if self._aviso_personal else ()),
                   *(("mifirma",) if self._firma_propia else ()))
        permitidos = {"estilo": estilos, "fondo": FONDOS, "tema": ("claro", "oscuro"), "modo": ("tarjeta", "gaudi")}
        if not isinstance(valores, dict):
            return {}
        return {clave: valores[clave] for clave, opciones in permitidos.items() if valores.get(clave) in opciones}

    @_responder
    def guardar_preferencias(self, valores):
        guardar_json(carpeta_datos() / "preferencias.json", {
            clave: valores.get(clave) for clave in ("estilo", "fondo", "tema", "modo")
        })

    @contextmanager
    def _operacion(self):
        """Impide cerrar la ventana o cambiar de documento mientras se firma."""
        if not self._ocupado.acquire(blocking=False):
            raise ValueError("Esperá a que termine la operación actual.")
        try:
            yield
        finally:
            self._ocupado.release()

    def _avisar(self, evento, detalle):
        self._ventana.run_js(f"window.firmaPDF.recibir({json.dumps(evento)}, {json.dumps(detalle)})")

    def _conectar(self, ventana):
        self._ventana = ventana
        ventana.events.closing += lambda: not self._ocupado.locked()
        ventana.events.loaded += self._al_cargar

    def _al_cargar(self):
        self._ventana.dom.document.events.drop += DOMEventHandler(self._soltar, prevent_default=True)


def direccion_interfaz():
    """La interfaz se carga desde el disco, sin puertos.

    Con una ruta común, pywebview la sirve por HTTP, y con un perfil persistente usa siempre el puerto 42001: si otro
    programa lo tiene o Windows lo reserva, la ventana queda en «127.0.0.1 refused to connect» (eSign 1.3.4 y 1.3.5).
    Con file:// no arranca ningún servidor.
    """
    return (WEB / "index.html").resolve().as_uri()


def main(*, version=None, comprobar_actualizaciones=None, buzon=None, reinicio=None):
    programa = argparse.ArgumentParser(description="eSign con tarjeta o GAUDI y aviso visible.")
    programa.add_argument("archivo", type=Path, nargs="?", help="PDF para abrir al iniciar.")
    programa.add_argument("--modulo", type=Path, help="Ruta a un módulo PKCS#11 alternativo.")
    programa.add_argument("--depurar", action="store_true", help="Abrir las herramientas de desarrollo.")
    args = programa.parse_args()
    aplicacion = Aplicacion(args.modulo, args.archivo and args.archivo.resolve(), version=version,
                            comprobar_actualizaciones=comprobar_actualizaciones, buzon=buzon, reinicio=reinicio)
    ventana = webview.create_window(
        "eSign", direccion_interfaz(), js_api=aplicacion, width=1280, height=860, min_size=(820, 620),
        background_color="#DFE4DF",
    )
    aplicacion._conectar(ventana)
    preparar_proceso()
    # En Windows, el perfil de WebView2 queda en la carpeta de datos de eSign. Por defecto pywebview crea uno nuevo en
    # una carpeta temporal en cada arranque y lo borra al cerrar: WebView2 arrancaba siempre en frío. La interfaz es
    # local y no usa cookies, así que el perfil no guarda nada personal.
    perfil = {"private_mode": False, "storage_path": str(carpeta_datos() / "webview")} if ES_WINDOWS else {}
    webview.start(http_server=False, debug=args.depurar, icon=icono_ventana(), **perfil)


if __name__ == "__main__":
    main()

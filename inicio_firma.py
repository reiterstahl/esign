"""Entrada del ejecutable y ciclo de actualización de la instalación Windows."""

import faulthandler
import json
import logging
import os
import subprocess
import sys
from enum import IntEnum
from pathlib import Path
from threading import Lock
from urllib.parse import urlsplit

import velopack

from actualizaciones import NOMBRE_FIRMA, NOMBRE_MANIFIESTO, AvanceDescarga, Publicacion, automaticas
from plataforma import SIN_CONSOLA, avisar, carpeta_datos, instancia


CONFIGURACION = Path(__file__).with_name("distribucion.json")
BUSCAR = "--buscar-actualizaciones"
COMPROBAR = "--comprobar-actualizaciones"
CONSULTAR = "--consultar-actualizaciones"
# Lo usa GitHub Actions para comprobar que la app empaquetada verifica la firma del canal.
VERIFICAR_CANAL = "--verificar-canal"
# Con ESIGN_TRAZA, cada paso de la actualización queda en traza.log (diagnóstico de CI).
TRAZA = os.environ.get("ESIGN_TRAZA") == "1"


def _traza(mensaje):
    if TRAZA:
        datos = carpeta_datos()
        datos.mkdir(parents=True, exist_ok=True)
        with open(datos / "traza.log", "a", encoding="utf-8") as archivo:
            archivo.write(f"{mensaje}\n")


class EstadoActualizacion(IntEnum):
    AL_DIA = 0
    ERROR = 1
    PREPARADA = 2
    SIN_CANAL = 3
    EN_CURSO = 4
    DISPONIBLE = 5


class BusquedaActualizaciones:
    """Comparte la búsqueda de arranque con la solicitada desde la ventana."""

    def __init__(self):
        self._proceso = None
        self._cerrojo = Lock()

    def iniciar(self):
        with self._cerrojo:
            if self._proceso is None or self._proceso.poll() is not None:
                self._proceso = subprocess.Popen([sys.executable, COMPROBAR], creationflags=SIN_CONSOLA)
            return self._proceso

    def comprobar(self, descargar):
        try:
            proceso = self.iniciar() if descargar else subprocess.Popen(
                [sys.executable, CONSULTAR], creationflags=SIN_CONSOLA,
            )
            return EstadoActualizacion(proceso.wait()).name.lower()
        except (OSError, ValueError):
            return EstadoActualizacion.ERROR.name.lower()


def _gestor(fuente):
    if fuente:
        # Este URL sirve los archivos del canal. Evita que Velopack lo trate como un repositorio de GitHub.
        origen = velopack.HttpSource(fuente, velopack.HttpOptions([], 120_000)) if _es_remoto(fuente) else fuente
        gestor = velopack.UpdateManager(origen)
        if gestor.get_current_version() and not gestor.get_is_portable():
            return gestor


def _es_remoto(fuente):
    return bool(fuente) and urlsplit(fuente).scheme in {"http", "https"}


def _pendiente(gestor, fuente, datos):
    pendiente = gestor.get_update_pending_restart()
    if pendiente is None or not _es_remoto(fuente):
        return pendiente
    try:
        publicacion = Publicacion.recuperar(datos)
    except Exception:
        return None
    if publicacion and pendiente.FileName == publicacion.nombre and publicacion.coincide(_ruta_paquete(publicacion)):
        return publicacion.activo()


def _ruta_paquete(publicacion):
    return Path(sys.executable).parent.parent / "packages" / publicacion.nombre


def _descargar_actualizacion(fuente, datos, version, *, descargar):
    paso = "iniciar el actualizador"
    _traza(f"inicio descargar={descargar} fuente={fuente}")
    try:
        gestor = _gestor(fuente)
        remoto = _es_remoto(fuente)
        if gestor is None and not remoto:
            return EstadoActualizacion.SIN_CANAL
        if not descargar:
            if gestor is not None and automaticas() and _pendiente(gestor, fuente, datos) is not None:
                return EstadoActualizacion.PREPARADA
            disponible = Publicacion.consultar(fuente, version) if remoto else gestor.check_for_updates()
            return EstadoActualizacion.DISPONIBLE if disponible else EstadoActualizacion.AL_DIA
        with instancia(datos, "actualizacion.lock") as disponible:
            if not disponible:
                return EstadoActualizacion.EN_CURSO
            descargar = gestor is not None and automaticas()
            if descargar and _pendiente(gestor, fuente, datos) is not None:
                return EstadoActualizacion.PREPARADA
            paso = "consultar el canal de actualizaciones"
            _traza(f"consultar gestor={gestor is not None} automaticas={automaticas()}")
            publicacion = Publicacion.consultar(fuente, version) if remoto else None
            actualizacion = publicacion if remoto else gestor.check_for_updates()
            if actualizacion is None:
                return EstadoActualizacion.AL_DIA
            if not descargar or not automaticas():
                return EstadoActualizacion.DISPONIBLE
            paso = "descargar el paquete de actualización"
            _traza(f"descargar {getattr(publicacion, 'nombre', None)}")
            if publicacion:
                paquete = _ruta_paquete(publicacion)
                if paquete.exists() and not publicacion.coincide(paquete):
                    paquete.unlink()
                actualizacion = velopack.UpdateInfo(publicacion.activo(), [], False)
            avance = AvanceDescarga(datos)
            avance(0)
            _traza("download_updates")
            try:
                gestor.download_updates(actualizacion, avance)
            finally:
                avance.terminar()
            _traza("descargado")
            if publicacion:
                if not publicacion.coincide(paquete):
                    raise ValueError("El paquete descargado difiere del manifiesto firmado.")
                publicacion.guardar(datos)
            return EstadoActualizacion.PREPARADA
    except BaseException as error:
        # Velopack está escrito en Rust: sus pánicos llegan como PanicException, que no hereda de Exception.
        if isinstance(error, (KeyboardInterrupt, SystemExit)):
            raise
        _registrar(datos, "No se pudo %s (%s: %s).", paso, type(error).__name__, error)
        return EstadoActualizacion.ERROR


def _registrar(datos, mensaje, *argumentos):
    # Un registro propio: basicConfig no hace nada si una dependencia ya configuró el registro raíz.
    datos.mkdir(parents=True, exist_ok=True)
    registro = logging.getLogger("eSign.actualizaciones")
    registro.propagate = False
    registro.setLevel(logging.WARNING)
    manejador = logging.FileHandler(datos / "actualizaciones.log", encoding="utf-8")
    manejador.setFormatter(logging.Formatter("%(asctime)s %(message)s"))
    registro.addHandler(manejador)
    try:
        registro.warning(mensaje, *argumentos)
    finally:
        registro.removeHandler(manejador)
        manejador.close()


def iniciar():
    velopack.App().set_auto_apply_on_startup(False).run()
    configuracion = json.loads(CONFIGURACION.read_text(encoding="utf-8-sig"))
    argumentos = sys.argv[1:]
    if argumentos == ["--version"]:
        print(configuracion["version"])
        return 0

    if len(argumentos) == 2 and argumentos[0] == VERIFICAR_CANAL:
        carpeta = Path(argumentos[1])
        try:
            Publicacion.verificar((carpeta / NOMBRE_MANIFIESTO).read_bytes(), (carpeta / NOMBRE_FIRMA).read_bytes())
        except Exception as error:
            _registrar(carpeta_datos(), "No se pudo verificar el canal (%s: %s).", type(error).__name__, error)
            return 1
        return 0

    fuente = configuracion.get("actualizaciones")
    datos = carpeta_datos()
    if argumentos in ([BUSCAR], [COMPROBAR], [CONSULTAR]):
        estado = _descargar_actualizacion(fuente, datos, configuracion["version"], descargar=argumentos != [CONSULTAR])
        return estado if argumentos != [BUSCAR] else int(estado == EstadoActualizacion.ERROR)

    from firma_app import main

    if not fuente or "--help" in argumentos or "-h" in argumentos:
        return main(version=configuracion["version"])
    with instancia(datos) as disponible:
        if not disponible:
            avisar("eSign ya está abierto.")
            return 0
        busqueda = BusquedaActualizaciones()
        try:
            if automaticas() and (gestor := _gestor(fuente)) is not None:
                with instancia(datos, "actualizacion.lock") as disponible:
                    if disponible and (pendiente := _pendiente(gestor, fuente, datos)) is not None:
                        gestor.apply_updates_and_restart_with_args(pendiente, argumentos)
                        return 0
                busqueda.iniciar()
        except Exception:
            # Una caída del canal no impide iniciar el firmador.
            pass
        return main(version=configuracion["version"], comprobar_actualizaciones=busqueda.comprobar)


def _trazar_actualizaciones():
    import actualizaciones

    for nombre in ("_leer", "_verificar", "_raiz_sigstore"):
        original = getattr(actualizaciones, nombre)

        def envoltura(*argumentos, _original=original, _nombre=nombre):
            _traza(f"-> {_nombre}")
            resultado = _original(*argumentos)
            _traza(f"<- {_nombre}")
            return resultado

        setattr(actualizaciones, nombre, envoltura)


if __name__ == "__main__":
    if TRAZA:
        _trazar_actualizaciones()
        carpeta_datos().mkdir(parents=True, exist_ok=True)
        faulthandler.enable(open(carpeta_datos() / "traza.log", "a", encoding="utf-8"))
        _traza(f"argumentos {sys.argv[1:]}")
        try:
            codigo = iniciar()
        except BaseException:
            import traceback
            _traza(traceback.format_exc())
            raise
        _traza(f"salida {codigo}")
        sys.exit(codigo)
    sys.exit(iniciar())

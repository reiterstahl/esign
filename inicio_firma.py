"""Entrada del ejecutable y ciclo de actualización de la instalación Windows."""

import json
import logging
import subprocess
import sys
from enum import IntEnum
from pathlib import Path
from threading import Lock, Timer
from urllib.parse import urlsplit

import velopack

from actualizaciones import NOMBRE_FIRMA, NOMBRE_MANIFIESTO, AvanceDescarga, Publicacion, automaticas
import menu_windows
from plataforma import SIN_CONSOLA, avisar, carpeta_datos, instancia, permitir_primer_plano
from reenvio import Buzon, enviar


CONFIGURACION = Path(__file__).with_name("distribucion.json")
BUSCAR = "--buscar-actualizaciones"
COMPROBAR = "--comprobar-actualizaciones"
CONSULTAR = "--consultar-actualizaciones"
# Lo pide la persona desde Acerca de: descarga aunque las actualizaciones automáticas estén desactivadas.
DESCARGAR = "--descargar-actualizacion"
# Al abrir, la búsqueda espera: así no compite por disco y procesador con la ventana que se está abriendo.
ESPERA_BUSQUEDA = 20
# Lo usa GitHub Actions para comprobar que la app empaquetada verifica la firma del canal.
VERIFICAR_CANAL = "--verificar-canal"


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

    def iniciar(self, modo=COMPROBAR):
        with self._cerrojo:
            if self._proceso is None or self._proceso.poll() is not None:
                self._proceso = subprocess.Popen([sys.executable, modo], creationflags=SIN_CONSOLA)
            return self._proceso

    def iniciar_mas_tarde(self):
        temporizador = Timer(ESPERA_BUSQUEDA, self.iniciar)
        temporizador.daemon = True
        temporizador.start()

    def comprobar(self, descargar):
        try:
            if not descargar:
                proceso = subprocess.Popen([sys.executable, CONSULTAR], creationflags=SIN_CONSOLA)
                return EstadoActualizacion(proceso.wait()).name.lower()
            # Si ya corre la búsqueda de arranque, se espera. Con las automáticas desactivadas, esa búsqueda no
            # descarga: entonces se lanza la descarga que pidió la persona.
            estado = EstadoActualizacion(self.iniciar(DESCARGAR).wait())
            if estado == EstadoActualizacion.DISPONIBLE:
                estado = EstadoActualizacion(self.iniciar(DESCARGAR).wait())
            return estado.name.lower()
        except (OSError, ValueError):
            return EstadoActualizacion.ERROR.name.lower()


class ReinicioParaActualizar:
    """«Reiniciar para instalar»: la ventana se cierra y Velopack instala la versión descargada y vuelve a abrir eSign."""

    def __init__(self, fuente, datos):
        self._fuente, self._datos = fuente, datos
        self.pedido = False

    def pendiente(self):
        gestor = _gestor(self._fuente)
        return gestor, (_pendiente(gestor, self._fuente, self._datos) if gestor is not None else None)

    def aplicar(self):
        gestor, pendiente = self.pendiente()
        if pendiente is None:
            return False
        with instancia(self._datos, "actualizacion.lock") as disponible:
            if not disponible:
                return False
            gestor.apply_updates_and_restart_with_args(pendiente, [])
        return True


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


def _descargar_actualizacion(fuente, datos, version, *, descargar, forzar=False):
    paso = "iniciar el actualizador"
    try:
        gestor = _gestor(fuente)
        remoto = _es_remoto(fuente)
        if gestor is None and not remoto:
            return EstadoActualizacion.SIN_CANAL
        if not descargar:
            # Una versión ya descargada se ofrece para instalar aunque las automáticas estén desactivadas.
            if gestor is not None and _pendiente(gestor, fuente, datos) is not None:
                return EstadoActualizacion.PREPARADA
            disponible = Publicacion.consultar(fuente, version) if remoto else gestor.check_for_updates()
            return EstadoActualizacion.DISPONIBLE if disponible else EstadoActualizacion.AL_DIA
        with instancia(datos, "actualizacion.lock") as disponible:
            if not disponible:
                return EstadoActualizacion.EN_CURSO
            permitida = forzar or automaticas()
            descargar = gestor is not None and permitida
            if descargar and _pendiente(gestor, fuente, datos) is not None:
                return EstadoActualizacion.PREPARADA
            paso = "consultar el canal de actualizaciones"
            publicacion = Publicacion.consultar(fuente, version) if remoto else None
            actualizacion = publicacion if remoto else gestor.check_for_updates()
            if actualizacion is None:
                return EstadoActualizacion.AL_DIA
            if not descargar or not (forzar or automaticas()):
                return EstadoActualizacion.DISPONIBLE
            paso = "descargar el paquete de actualización"
            if publicacion:
                paquete = _ruta_paquete(publicacion)
                if paquete.exists() and not publicacion.coincide(paquete):
                    paquete.unlink()
                actualizacion = velopack.UpdateInfo(publicacion.activo(), [], False)
            avance = AvanceDescarga(datos)
            avance(0)
            try:
                gestor.download_updates(actualizacion, avance)
            finally:
                avance.terminar()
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


# Hooks de Velopack: corren en un proceso aparte al instalar, actualizar o desinstalar. Un fallo acá no debe
# impedir ninguna de esas operaciones; al abrir eSign se intenta de nuevo.
def _registrar_menu(*_):
    try:
        if (ejecutable := menu_windows.instalacion_velopack()) is not None:
            menu_windows.registrar(ejecutable)
    except Exception:
        pass


def _quitar_menu(*_):
    try:
        menu_windows.eliminar()
    except Exception:
        pass


def _asegurar_menu(datos):
    # Respaldo de los hooks de Velopack: repara las entradas del Explorador si faltan o quedaron viejas.
    try:
        if (ejecutable := menu_windows.instalacion_velopack()) is not None:
            menu_windows.asegurar(ejecutable)
    except Exception as error:
        _registrar(datos, "No se pudo registrar «Firmar con eSign» (%s: %s).", type(error).__name__, error)


def _pdfs_de(argumentos):
    return [str(Path(argumento).resolve()) for argumento in argumentos
            if not argumento.startswith("-") and argumento.lower().endswith(".pdf")]


def _pasar_a_la_ventana_abierta(datos, argumentos):
    rutas = _pdfs_de(argumentos)
    permitir_primer_plano()
    if enviar(datos, rutas, espera=30 if rutas else 5):
        return
    if rutas:
        avisar("No se pudo pasar el PDF a la ventana de eSign que ya está abierta. Arrastralo a esa ventana.")
    else:
        avisar("eSign ya está abierto.")


def iniciar():
    (velopack.App().set_auto_apply_on_startup(False)
     .on_after_install_fast_callback(_registrar_menu)
     .on_after_update_fast_callback(_registrar_menu)
     .on_before_uninstall_fast_callback(_quitar_menu)
     .run())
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
    if argumentos in ([BUSCAR], [COMPROBAR], [CONSULTAR], [DESCARGAR]):
        estado = _descargar_actualizacion(fuente, datos, configuracion["version"], descargar=argumentos != [CONSULTAR],
                                          forzar=argumentos == [DESCARGAR])
        return estado if argumentos != [BUSCAR] else int(estado == EstadoActualizacion.ERROR)

    from firma_app import main

    if not fuente or "--help" in argumentos or "-h" in argumentos:
        return main(version=configuracion["version"])
    with instancia(datos) as disponible:
        if not disponible:
            _pasar_a_la_ventana_abierta(datos, argumentos)
            return 0
        busqueda = BusquedaActualizaciones()
        try:
            if automaticas() and (gestor := _gestor(fuente)) is not None:
                with instancia(datos, "actualizacion.lock") as disponible:
                    if disponible and (pendiente := _pendiente(gestor, fuente, datos)) is not None:
                        gestor.apply_updates_and_restart_with_args(pendiente, argumentos)
                        return 0
                busqueda.iniciar_mas_tarde()
        except Exception:
            # Una caída del canal no impide iniciar el firmador.
            pass
        _asegurar_menu(datos)
        try:
            buzon = Buzon(datos)
        except Exception as error:
            # Sin buzón, eSign funciona igual: solo no recibe PDF de otro arranque.
            _registrar(datos, "No se pudo abrir el canal entre ventanas (%s: %s).", type(error).__name__, error)
            buzon = None
        reinicio = ReinicioParaActualizar(fuente, datos)
        estado = main(version=configuracion["version"], comprobar_actualizaciones=busqueda.comprobar, buzon=buzon,
                      reinicio=reinicio)
        if reinicio.pedido:
            try:
                reinicio.aplicar()
            except BaseException as error:
                if isinstance(error, (KeyboardInterrupt, SystemExit)):
                    raise
                _registrar(datos, "No se pudo aplicar la actualización (%s: %s).", type(error).__name__, error)
        return estado


if __name__ == "__main__":
    sys.exit(iniciar())

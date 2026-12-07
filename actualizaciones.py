"""Preferencia local y autenticación del canal de actualización de eSign."""

from base64 import b64decode, b64encode
from dataclasses import dataclass
from hashlib import file_digest
import json
from pathlib import Path
import re
from time import time
from urllib.parse import quote
from urllib.request import Request, urlopen

from firma_movil import guardar_json
from plataforma import carpeta_datos


NOMBRE_MANIFIESTO = "releases.win.json"
NOMBRE_FIRMA = NOMBRE_MANIFIESTO + ".sigstore.json"
PAQUETE = "Reiterstahl.eSign"
IDENTIDAD = "https://github.com/reiterstahl/esign/.github/workflows/paquete-windows.yml@refs/heads/main"
EMISOR = "https://token.actions.githubusercontent.com"
TUF_SIGSTORE = "https://tuf-repo-cdn.sigstore.dev"
LIMITE = 256 * 1024
AVANCE = "actualizacion-avance.json"
# Si el proceso que descarga deja de informar durante este tiempo, la ventana deja de mostrar la barra.
VIGENCIA_AVANCE = 90


def automaticas():
    try:
        valores = json.loads((carpeta_datos() / "actualizaciones.json").read_text(encoding="utf-8"))
        return valores.get("automaticas") is not False
    except (OSError, ValueError, AttributeError):
        return True


def guardar_automaticas(habilitadas):
    if type(habilitadas) is not bool:
        raise ValueError("Elegí si querés activar las actualizaciones automáticas.")
    guardar_json(carpeta_datos() / "actualizaciones.json", {"automaticas": habilitadas})


class AvanceDescarga:
    """Comparte con la ventana el porcentaje de la descarga, que ocurre en otro proceso."""

    def __init__(self, datos):
        self.ruta = datos / AVANCE
        self.ultimo = None

    def __call__(self, porcentaje, *_):
        try:
            valor = max(0, min(100, int(porcentaje)))
            if valor != self.ultimo:
                self.ultimo = valor
                guardar_json(self.ruta, {"porcentaje": valor})
        except (OSError, TypeError, ValueError):
            pass  # La barra es solo informativa: nunca interrumpe la descarga.

    def terminar(self):
        self.ruta.unlink(missing_ok=True)


def avance_descarga(datos=None):
    """Porcentaje de la descarga en curso, o None si no hay ninguna."""
    ruta = (datos or carpeta_datos()) / AVANCE
    try:
        if time() - ruta.stat().st_mtime > VIGENCIA_AVANCE:
            return None
        valor = json.loads(ruta.read_text(encoding="utf-8")).get("porcentaje")
    except (OSError, ValueError, AttributeError):
        return None
    return valor if type(valor) is int and 0 <= valor <= 100 else None


def _version(texto):
    if not re.fullmatch(r"[0-9]{1,6}(\.[0-9]{1,6}){2}", texto):
        raise ValueError("El canal anunció una versión inválida.")
    return tuple(map(int, texto.split(".")))


# macOS no se actualiza solo: Acerca de consulta el último release y, si trae el .dmg, ofrece su página.
RELEASES_GITHUB = "https://api.github.com/repos/reiterstahl/esign/releases/latest"
PAGINA_RELEASES = "https://github.com/reiterstahl/esign/releases/"
PAQUETE_MACOS = "eSign-macOS.dmg"


def version_nueva_macos(actual, fuente=RELEASES_GITHUB):
    """Versión del último release si es más nueva que la actual y trae el paquete de macOS. Si no, None."""
    peticion = Request(fuente, headers={"Accept": "application/vnd.github+json", "User-Agent": "eSign"})
    with urlopen(peticion, timeout=10) as respuesta:
        contenido = respuesta.read(LIMITE + 1)
    if len(contenido) > LIMITE:
        raise ValueError("La respuesta de GitHub es demasiado grande.")
    release = json.loads(contenido)
    etiqueta = release.get("tag_name")
    if not isinstance(etiqueta, str) or not etiqueta.startswith("v"):
        raise ValueError("El release no tiene una versión válida.")
    version = etiqueta[1:]
    if not str(release.get("html_url", "")).startswith(PAGINA_RELEASES):
        raise ValueError("El release no pertenece a eSign.")
    if release.get("draft") or release.get("prerelease"):
        return None
    if not any(isinstance(a, dict) and a.get("name") == PAQUETE_MACOS for a in release.get("assets") or ()):
        return None
    return version if _version(version) > _version(actual) else None


def _leer(fuente, nombre):
    with urlopen(f"{fuente.rstrip('/')}/{nombre}", timeout=10) as respuesta:
        if not respuesta.geturl().startswith("https://"):
            raise ValueError("El canal de actualizaciones requiere HTTPS.")
        contenido = respuesta.read(LIMITE + 1)
    if len(contenido) > LIMITE:
        raise ValueError("El manifiesto de actualizaciones es demasiado grande.")
    return contenido


def _raiz_sigstore():
    """Raíz de confianza de producción que trae sigstore, la misma que usa Verifier.production(offline=True).

    Esa función la lee con importlib.resources, que en la app empaquetada con Python 3.11 falla. Se lee el archivo
    directamente.
    """
    import sigstore
    from sigstore.models import TrustedRoot

    ruta = Path(sigstore.__file__).parent / "_store" / quote(TUF_SIGSTORE, safe="") / "trusted_root.json"
    return TrustedRoot.from_file(str(ruta))


def _verificar(manifiesto, firma):
    from sigstore.models import Bundle
    from sigstore.verify import Verifier, policy

    Verifier(trusted_root=_raiz_sigstore()).verify_artifact(
        manifiesto, Bundle.from_json(firma), policy.Identity(identity=IDENTIDAD, issuer=EMISOR),
    )


@dataclass(frozen=True)
class Publicacion:
    version: str
    nombre: str
    sha256: str
    tamano: int
    manifiesto: bytes
    firma: bytes

    @classmethod
    def verificar(cls, manifiesto, firma):
        _verificar(manifiesto, firma)
        paquete, = json.loads(manifiesto)["Assets"]
        version = paquete["Version"]
        _version(version)
        nombre = f"{PAQUETE}-{version}-full.nupkg"
        sha256, tamano = paquete["SHA256"], paquete["Size"]
        if (paquete["PackageId"] != PAQUETE or paquete["FileName"] != nombre or paquete["Type"] != "Full"
                or not re.fullmatch(r"[a-fA-F0-9]{64}", sha256) or type(tamano) is not int or tamano <= 0):
            raise ValueError("El manifiesto no contiene un paquete completo válido de eSign.")
        return cls(version, nombre, sha256.lower(), tamano, manifiesto, firma)

    @classmethod
    def consultar(cls, fuente, actual):
        if not fuente.startswith("https://"):
            raise ValueError("El canal de actualizaciones requiere HTTPS.")
        manifiesto = _leer(fuente, NOMBRE_MANIFIESTO)
        firma = _leer(fuente, NOMBRE_FIRMA)
        version = cls.verificar(manifiesto, firma)
        return version if _version(version.version) > _version(actual) else None

    @classmethod
    def recuperar(cls, datos):
        try:
            contenido = json.loads((datos / "actualizacion-verificada.json").read_text(encoding="utf-8"))
            return cls.verificar(b64decode(contenido["manifiesto"], validate=True), b64decode(contenido["firma"], validate=True))
        except FileNotFoundError:
            return None

    def guardar(self, datos):
        guardar_json(datos / "actualizacion-verificada.json", {
            "manifiesto": b64encode(self.manifiesto).decode("ascii"),
            "firma": b64encode(self.firma).decode("ascii"),
        })

    def coincide(self, archivo: Path):
        try:
            with archivo.open("rb") as entrada:
                return archivo.stat().st_size == self.tamano and file_digest(entrada, "sha256").hexdigest() == self.sha256
        except FileNotFoundError:
            return False

    def activo(self):
        from velopack import VelopackAsset

        return VelopackAsset(PAQUETE, self.version, "Full", self.nombre, "", self.sha256, self.tamano, "", "")

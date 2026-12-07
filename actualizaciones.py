"""Preferencia local y autenticación del canal de actualización de eSign."""

from base64 import b64decode, b64encode
from dataclasses import dataclass
from hashlib import file_digest
import json
from pathlib import Path
import re
from urllib.request import urlopen

from firma_movil import guardar_json
from plataforma import carpeta_datos


NOMBRE_MANIFIESTO = "releases.win.json"
NOMBRE_FIRMA = NOMBRE_MANIFIESTO + ".sigstore.json"
PAQUETE = "Reiterstahl.eSign"
IDENTIDAD = "https://github.com/reiterstahl/esign/.github/workflows/paquete-windows.yml@refs/heads/main"
EMISOR = "https://token.actions.githubusercontent.com"
LIMITE = 256 * 1024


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


def _version(texto):
    if not re.fullmatch(r"[0-9]{1,6}(\.[0-9]{1,6}){2}", texto):
        raise ValueError("El canal anunció una versión inválida.")
    return tuple(map(int, texto.split(".")))


def _leer(fuente, nombre):
    with urlopen(f"{fuente.rstrip('/')}/{nombre}", timeout=10) as respuesta:
        if not respuesta.geturl().startswith("https://"):
            raise ValueError("El canal de actualizaciones requiere HTTPS.")
        contenido = respuesta.read(LIMITE + 1)
    if len(contenido) > LIMITE:
        raise ValueError("El manifiesto de actualizaciones es demasiado grande.")
    return contenido


def _verificar(manifiesto, firma):
    from sigstore.models import Bundle
    from sigstore.verify import Verifier, policy

    Verifier.production(offline=True).verify_artifact(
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

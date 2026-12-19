"""Los lockfiles (requirements.txt y requirements-empaquetar.txt) deben corresponder a requirements.in.

Se regeneran con el comando que figura al principio de cada uno. Esta prueba avisa si alguien cambió una versión en
requirements.in y olvidó regenerarlos.
"""

from pathlib import Path
import re
import unittest

RAIZ = Path(__file__).resolve().parent.parent
FIJADA = re.compile(r"^([A-Za-z0-9_.-]+)(?:\[[^\]]*\])?==([^\s;\\]+)", re.MULTILINE)


def _nombre(paquete):
    return re.sub(r"[-_.]+", "-", paquete).lower()


def _fijadas(texto):
    return {_nombre(nombre): version for nombre, version in FIJADA.findall(texto)}


class PruebasDependencias(unittest.TestCase):
    def test_los_lockfiles_respetan_las_versiones_elegidas(self):
        elegidas = _fijadas((RAIZ / "requirements.in").read_text(encoding="utf-8"))
        elegidas |= _fijadas((RAIZ / "requirements-empaquetar.in").read_text(encoding="utf-8"))
        for archivo in ("requirements.txt", "requirements-empaquetar.txt"):
            bloqueadas = _fijadas((RAIZ / archivo).read_text(encoding="utf-8"))
            for nombre, version in elegidas.items():
                if archivo == "requirements.txt" and nombre == "pyinstaller":
                    continue
                with self.subTest(archivo=archivo, paquete=nombre):
                    self.assertEqual(bloqueadas.get(nombre), version, f"Regenerá {archivo}.")

    def test_el_empaquetado_usa_las_mismas_versiones_que_la_app(self):
        app = _fijadas((RAIZ / "requirements.txt").read_text(encoding="utf-8"))
        empaquetado = _fijadas((RAIZ / "requirements-empaquetar.txt").read_text(encoding="utf-8"))
        distintas = {nombre: (version, empaquetado[nombre]) for nombre, version in app.items()
                     if nombre in empaquetado and empaquetado[nombre] != version}
        self.assertEqual(distintas, {})

    def test_cada_paquete_trae_su_hash(self):
        for archivo in ("requirements.txt", "requirements-empaquetar.txt"):
            requisitos = re.split(r"\n(?=\S)", (RAIZ / archivo).read_text(encoding="utf-8"))
            for requisito in requisitos:
                if requisito.startswith("#") or not requisito.strip():
                    continue
                with self.subTest(archivo=archivo, requisito=requisito.split(maxsplit=1)[0]):
                    self.assertIn("--hash=sha256:", requisito)

"""Teclado, mouse y capturas en una Mac, para `usar.py`."""

import json
from pathlib import Path
import subprocess
from time import monotonic, sleep

import Quartz as Q

TECLAS = {"Return": 36, "Tab": 48, "Escape": 53, "a": 0, "o": 31, "q": 12}


def ventana(pid):
    """La ventana más grande del proceso, en puntos: x, y, ancho, alto."""
    todas = Q.CGWindowListCopyWindowInfo(Q.kCGWindowListOptionOnScreenOnly | Q.kCGWindowListExcludeDesktopElements, Q.kCGNullWindowID)
    suyas = [w[Q.kCGWindowBounds] for w in todas if w[Q.kCGWindowOwnerPID] == pid and w[Q.kCGWindowLayer] == 0]
    r = max(suyas, key=lambda r: r["Width"] * r["Height"], default=None)
    return r and tuple(int(r[c]) for c in ("X", "Y", "Width", "Height"))


def pantalla():
    r = Q.CGDisplayBounds(Q.CGMainDisplayID())
    return int(r.size.width), int(r.size.height)


def agrandar(ancho, alto):
    """Las Mac de GitHub arrancan en 1024 × 768: elige el modo más chico donde entre la ventana de siempre."""
    monitor = Q.CGMainDisplayID()
    modos = [(Q.CGDisplayModeGetWidth(m), Q.CGDisplayModeGetHeight(m), i, m)
             for i, m in enumerate(Q.CGDisplayCopyAllDisplayModes(monitor, None))]
    sirven = sorted(m for m in modos if m[0] >= ancho and m[1] >= alto)
    assert sirven, f"no hay un modo de {ancho} × {alto}: {[m[:2] for m in modos]}"
    Q.CGDisplaySetDisplayMode(monitor, sirven[0][3], None)
    sleep(2)
    print("pantalla de", *pantalla(), flush=True)


def mandar(evento):
    Q.CGEventPost(Q.kCGHIDEventTap, evento)
    sleep(0.03)


def clic(x, y):
    for tipo in (Q.kCGEventMouseMoved, Q.kCGEventLeftMouseDown, Q.kCGEventLeftMouseUp):
        mandar(Q.CGEventCreateMouseEvent(None, tipo, (x, y), Q.kCGMouseButtonLeft))


def arrastrar(desde, hasta, pasos=12):
    mandar(Q.CGEventCreateMouseEvent(None, Q.kCGEventMouseMoved, desde, Q.kCGMouseButtonLeft))
    mandar(Q.CGEventCreateMouseEvent(None, Q.kCGEventLeftMouseDown, desde, Q.kCGMouseButtonLeft))
    for n in range(1, pasos + 1):
        punto = tuple(a + (b - a) * n / pasos for a, b in zip(desde, hasta))
        mandar(Q.CGEventCreateMouseEvent(None, Q.kCGEventLeftMouseDragged, punto, Q.kCGMouseButtonLeft))
    mandar(Q.CGEventCreateMouseEvent(None, Q.kCGEventLeftMouseUp, hasta, Q.kCGMouseButtonLeft))


def pulsar(codigo, texto=None, marcas=0):
    for abajo in (True, False):
        e = Q.CGEventCreateKeyboardEvent(None, codigo, abajo)
        Q.CGEventSetFlags(e, marcas)
        if texto:
            Q.CGEventKeyboardSetUnicodeString(e, len(texto), texto)
        mandar(e)


def tecla(nombre):
    *con, cual = nombre.split("+")
    # Lo que en Linux es Ctrl, en una Mac es ⌘.
    if not con:
        return pulsar(TECLAS[cual])
    marca, comando = Q.kCGEventFlagMaskCommand, 55
    for codigo, abajo in ((comando, True), (TECLAS[cual], True), (TECLAS[cual], False), (comando, False)):
        e = Q.CGEventCreateKeyboardEvent(None, codigo, abajo)
        Q.CGEventSetFlags(e, 0 if (codigo, abajo) == (comando, False) else marca)
        mandar(e)


def escribir(texto):
    for letra in texto:
        pulsar(0, letra)


def informe_de_fallo(pid, espera=20):
    """En qué estaba el programa cuando se cayó, según macOS. El informe tarda unos segundos."""
    fin = monotonic() + espera
    while monotonic() < fin:
        for ruta in (Path.home() / "Library" / "Logs" / "DiagnosticReports").glob("*.ips"):
            try:
                i = json.loads(ruta.read_text().split("\n", 1)[1])
            except (ValueError, IndexError):
                continue  # Todavía se está escribiendo.
            if i.get("pid") != pid:
                continue
            hilo = i["threads"][i["faultingThread"]]
            partes = [f"{i['usedImages'][f['imageIndex']].get('name', '?')}: {f.get('symbol', hex(f['imageOffset']))}" for f in hilo["frames"][:30]]
            return "\n    ".join([f"{i.get('exception')} {i.get('termination')} {i.get('asi', '')}", *partes])
        sleep(1)
    return "macOS no dejó un informe"


def foto(ruta):
    subprocess.run(["/usr/sbin/screencapture", "-x", ruta], capture_output=True)

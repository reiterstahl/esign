"""Teclado, mouse y capturas en una Mac, para `usar.py`."""

import subprocess
from time import sleep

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


def mandar(evento):
    Q.CGEventPost(Q.kCGHIDEventTap, evento)
    sleep(0.03)


def clic(x, y):
    for tipo in (Q.kCGEventMouseMoved, Q.kCGEventLeftMouseDown, Q.kCGEventLeftMouseUp):
        mandar(Q.CGEventCreateMouseEvent(None, tipo, (x, y), Q.kCGMouseButtonLeft))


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
    pulsar(TECLAS[cual], marcas=Q.kCGEventFlagMaskCommand if con else 0)


def escribir(texto):
    for letra in texto:
        pulsar(0, letra)


def foto(ruta):
    subprocess.run(["/usr/sbin/screencapture", "-x", ruta], capture_output=True)

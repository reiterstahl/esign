"""Abre eSign.exe y comprueba que la interfaz cargue de verdad, con el puerto 42001 ocupado.

Lo usa GitHub Actions: python windows/probar_ventana.py <eSign.exe>
pywebview usa siempre el 42001 cuando sirve la interfaz por HTTP con un perfil persistente. Si otro programa lo tiene o
Windows lo reserva, la ventana muestra «127.0.0.1 refused to connect», como pasó con eSign 1.3.4 y 1.3.5.
"""

import asyncio
import json
import os
import socket
import subprocess
import sys
import time

import aiohttp


PUERTO_PYWEBVIEW = 42001
ESTADO = """JSON.stringify({
  direccion: location.href,
  protocolo: location.protocol,
  pantalla: document.body?.dataset.pantalla ?? "",
  version: document.getElementById("version-esign")?.textContent ?? "",
  css: document.getElementById("estilos") ? getComputedStyle(document.getElementById("estilos")).display : "",
  fuente: document.fonts.check('600 16px "Hanken Grotesk"'),
  estilos: document.querySelectorAll(".estilo").length,
})"""


def puerto_libre():
    with socket.socket() as prueba:
        prueba.bind(("127.0.0.1", 0))
        return prueba.getsockname()[1]


async def leer_estado(sesion, depuracion):
    async with sesion.get(f"http://127.0.0.1:{depuracion}/json/list") as respuesta:
        paginas = [p for p in json.loads(await respuesta.text()) if p.get("type") == "page"]
    if not paginas:
        return {}
    async with sesion.ws_connect(paginas[0]["webSocketDebuggerUrl"]) as canal:
        await canal.send_json({"id": 1, "method": "Runtime.evaluate", "params": {"expression": ESTADO}})
        async for mensaje in canal:
            respuesta = json.loads(mensaje.data)
            if respuesta.get("id") == 1:
                valor = respuesta.get("result", {}).get("result", {}).get("value")
                return json.loads(valor) if valor else {"direccion": paginas[0].get("url")}
    return {}


def cargada(estado):
    # La versión la escribe la interfaz con lo que responde Python: prueba que la conexión entre los dos funciona.
    return (estado.get("protocolo") == "file:" and estado.get("pantalla") == "inicio" and estado.get("css") == "grid"
            and estado.get("fuente") and estado.get("version", "").startswith("Versi") and estado.get("estilos", 0) >= 12)


def puertos_en_escucha(proceso):
    salida = subprocess.run(["netstat", "-ano", "-p", "TCP"], capture_output=True, text=True, errors="replace").stdout
    filas = [linea.split() for linea in salida.splitlines()]
    return sorted({fila[1] for fila in filas if len(fila) >= 5 and fila[0] == "TCP" and fila[2].endswith(":0")
                   and fila[4] == str(proceso)})


async def revisar(ejecutable):
    depuracion = puerto_libre()
    entorno = {**os.environ, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={depuracion}"}
    ventana = subprocess.Popen([ejecutable], env=entorno)
    estado, limite, inicio = {}, time.monotonic() + 60, time.monotonic()
    try:
        async with aiohttp.ClientSession(timeout=aiohttp.ClientTimeout(total=10)) as sesion:
            while time.monotonic() < limite and not cargada(estado):
                if ventana.poll() is not None:
                    print(f"eSign terminó con {ventana.returncode}.")
                    return False
                try:
                    estado = await leer_estado(sesion, depuracion) or estado
                except (aiohttp.ClientError, asyncio.TimeoutError, OSError, ValueError):
                    pass  # WebView2 todavía no abrió.
                await asyncio.sleep(0.25)
        escucha = puertos_en_escucha(ventana.pid)
        print(json.dumps({"segundos": round(time.monotonic() - inicio, 1), "puertos": escucha, **estado}, ensure_ascii=True, indent=2))
        return cargada(estado) and not escucha
    finally:
        subprocess.run(["taskkill", "/PID", str(ventana.pid), "/T", "/F"], capture_output=True)


def main():
    with socket.socket() as ocupado:
        ocupado.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        ocupado.bind(("127.0.0.1", PUERTO_PYWEBVIEW))
        ocupado.listen()
        return 0 if asyncio.run(revisar(sys.argv[1])) else 1


if __name__ == "__main__":
    sys.exit(main())

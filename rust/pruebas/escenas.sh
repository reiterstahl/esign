# Escenas de ventana.sh; corren dentro del contenedor.
mkdir -p "$HOME" /tmp/p; cp /programa/{esign.exe,pdfium.dll} /tmp/p/; cd /tmp/p || exit 1
(Xvfb :9 -screen 0 1290x900x24 >/dev/null 2>&1 &); export DISPLAY=:9; sleep 0.7
wineboot -i >/dev/null 2>&1
datos=$(winepath -u "$(wine cmd /c 'echo %LOCALAPPDATA%' 2>/dev/null | tr -d '\r')")/eSign

foto() { sleep "${2:-0.6}"; import -window root "/salida/$1.png"; }
clic() { xdotool mousemove "$1" "$2" click "${3:-1}"; sleep 0.25; }
tecla() { xdotool key --clearmodifiers "$@"; sleep 0.25; }
titulo() { xdotool search --name '^eSign' getwindowname 2>/dev/null | head -1; }
espera_titulo() {
  for _ in $(seq 120); do [ "$(titulo)" = "$1" ] && return; sleep 0.1; done
  echo "FALLA: se esperaba el título «$1» y hay «$(titulo)»"
}
abrir() {
  (wine esign.exe "$@" 2>/tmp/p/errores.txt &)
  espera_titulo "$1"
}
# Un PDF de tres páginas; la segunda, acostada.
hacer_pdf() {
  python3 - "$1" "${2:-3}" <<'P' 2>/dev/null || perl /pruebas/hacer-pdf.pl "$1" "${2:-3}"
import sys
n = int(sys.argv[2]); objetos = []
paginas = " ".join(f"{4 + 2 * i} 0 R" for i in range(n))
objetos.append("<</Type/Catalog/Pages 2 0 R>>")
objetos.append(f"<</Type/Pages/Kids[{paginas}]/Count {n}>>")
objetos.append("<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>")
for i in range(n):
    caja = "0 0 792 612" if i == 1 else "0 0 612 792"
    texto = f"BT /F 30 Tf 60 500 Td (Contrato de prueba, pagina {i + 1}) Tj ET 60 480 480 2 re f"
    objetos.append(f"<</Type/Page/Parent 2 0 R/MediaBox[{caja}]/Resources<</Font<</F 3 0 R>>>>/Contents {5 + 2 * i} 0 R>>")
    objetos.append(f"<</Length {len(texto)}>>stream\n{texto}\nendstream")
salida = b"%PDF-1.7\n"; lugares = []
for k, o in enumerate(objetos, 1):
    lugares.append(len(salida)); salida += f"{k} 0 obj\n{o}\nendobj\n".encode()
xref = len(salida)
salida += f"xref\n0 {len(objetos) + 1}\n0000000000 65535 f \n".encode() + b"".join(b"%010d 00000 n \n" % l for l in lugares)
salida += f"trailer<</Size {len(objetos) + 1}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF".encode()
open(sys.argv[1], "wb").write(salida)
P
}
con_pdf() { hacer_pdf /tmp/p/contrato.pdf; (wine esign.exe contrato.pdf 2>/tmp/p/errores.txt &); espera_titulo 'eSign · contrato.pdf'; sleep 2; }

inicio() { (wine esign.exe 2>/tmp/p/errores.txt &); espera_titulo eSign; foto inicio 2.5; }
editor() { con_pdf; foto editor; }

"$1"
[ -s /tmp/p/errores.txt ] && { echo "FALLA: errores al correr"; tail -5 /tmp/p/errores.txt; }
echo LISTO

# Escenas de ventana.sh; corren dentro del contenedor.
mkdir -p "$HOME" /tmp/p; cp /programa/{esign.exe,pdfium.dll} /tmp/p/; cd /tmp/p || exit 1
medida=1290x900; [ "$1" = chica ] && medida=1024x720
(Xvfb :9 -screen 0 ${medida}x24 >/dev/null 2>&1 &); export DISPLAY=:9; sleep 0.7
wineboot -i >/dev/null 2>&1
datos=$(winepath -u "$(wine cmd /c 'echo %LOCALAPPDATA%' 2>/dev/null | tr -d '\r')")/eSign
# El Windows de Wine está en inglés: las escenas van en español, menos la que lo prueba.
[ "$1" = ingles ] || { mkdir -p "$datos"; echo '{"idioma":"es"}' > "$datos/preferencias.json"; }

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

# Compara el color de un punto de la pantalla: punto x y color
punto() {
  local hay; hay=$(import -window root -crop "1x1+$1+$2" -depth 8 txt:- | grep -o '#[0-9A-F]\{6\}' | tail -1)
  [ "$hay" = "$3" ] || echo "FALLA: en $1,$2 se esperaba $3 y hay $hay"
}
# Elige un archivo en el diálogo de Windows.
en_dialogo() { sleep 1.5; xdotool type --delay 15 "$1"; sleep 0.3; tecla Return; sleep "${2:-1.5}"; }
guardado() { cat "$datos/$1" 2>/dev/null && echo || echo "(no hay $1)"; }

inicio() { (wine esign.exe 2>/tmp/p/errores.txt &); espera_titulo eSign; foto inicio 2.5; }
editor() { con_pdf; foto editor; }
# Sin elegir nada, sigue el idioma de Windows.
ingles() { con_pdf; foto ingles; }
# En un monitor chico entra entera, con el marco.
chica() {
  con_pdf; foto chica
  eval "$(xdotool getwindowgeometry --shell "$(xdotool search --name '^eSign' | head -1)")"
  echo "$X,$Y $WIDTH x $HEIGHT"
  [ "$X" -ge 0 ] && [ "$Y" -ge 0 ] && [ $((X + WIDTH)) -le 1024 ] && [ $((Y + HEIGHT)) -le 720 ] || echo "FALLA: la ventana se sale del monitor"
}
pagina() {
  con_pdf
  clic 700 60; foto pagina-2 1.2                       # página siguiente
  clic 540 60; sleep 0.8
  xdotool mousemove 395 780 mousedown 1; for i in 1 2 3 4 5 6; do xdotool mousemove_relative -- 40 -40; sleep 0.05; done
  xdotool mouseup 1; foto pagina-mover 0.8
  clic 1120 495; sleep 0.8                             # formato franja
  xdotool mousemove 590 400 keydown ctrl click 4 click 4 click 4 keyup ctrl; foto pagina-zoom 1.5
  clic 1115 700; sleep 0.4; clic 1080 758; foto pagina-razon 1
}
temas() {
  con_pdf; clic 1097 60; foto temas-oscuro 1
  clic 1190 618; foto temas-gaudi 1
  clic 735 590; sleep 0.4; guardado preferencias.json
}
gaudi() {
  con_pdf; clic 1190 618; foto gaudi-conectar 1
  clic 690 520; sleep 0.8; foto gaudi-listo
  clic 1115 811; foto gaudi-persona 1
}
rechazos() {
  echo 'esto no es un PDF' > roto.pdf
  (wine esign.exe roto.pdf 2>/tmp/p/errores.txt &); espera_titulo eSign; foto rechazos-roto 2.5
}
lote() {
  hacer_pdf uno.pdf 1; hacer_pdf dos.pdf 2; hacer_pdf tres.pdf 3; echo malo > malo.pdf
  (wine esign.exe uno.pdf dos.pdf malo.pdf tres.pdf 2>/tmp/p/errores.txt &); espera_titulo 'eSign · uno.pdf'; foto lote-1 2.5
  clic 1115 280; foto lote-2 2
}
firma() {
  convert -size 1200x400 xc:white -fill none -stroke '#14306b' -strokewidth 9 \
    -draw "path 'M 90,250 C 200,20 260,60 240,240 S 330,330 420,170 S 520,90 540,230 S 700,320 760,150 S 900,120 930,230 S 1040,270 1120,130'" firma.jpg
  con_pdf
  clic 1115 417; foto firma-vacia
  clic 451 503; en_dialogo 'Z:\tmp\p\firma.jpg' 3; foto firma-lista
}
hacer_docx() {
  python3 - "$1" <<'P'
import sys, zipfile
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
with zipfile.ZipFile(sys.argv[1], "w") as z:
    z.writestr("[Content_Types].xml", '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
    z.writestr("_rels/.rels", f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}" Target="word/document.xml"/></Relationships>')
    z.writestr("word/document.xml", '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Hola</w:t></w:r></w:p></w:body></w:document>')
P
}
office() {
  hacer_docx carta.docx
  con_pdf; clic 983 60; en_dialogo 'Z:\tmp\p\carta.docx' 1.5; foto office-elegido
}

# Como lo deja Velopack: el primer proceso se queda con la ventana y los demás le pasan su PDF.
instalada() {
  mkdir -p eSign/current; cp esign.exe eSign/current/eSign.exe; cp pdfium.dll eSign/current/; : > eSign/Update.exe
  for n in uno dos tres; do hacer_pdf $n.pdf 1; done
  (wine eSign/current/eSign.exe uno.pdf 2>/tmp/p/errores.txt &); espera_titulo 'eSign · uno.pdf'
  for n in dos tres; do
    timeout 20 wine eSign/current/eSign.exe $n.pdf 2>>/tmp/p/errores.txt; echo "el de $n.pdf terminó con $?"
  done
  sleep 1.5; foto instalada-lote
  [ "$(titulo)" = 'eSign · uno.pdf' ] || echo "FALLA: cambió de documento: $(titulo)"
  wine reg query 'HKCU\Software\Classes\SystemFileAssociations\.pdf\shell\eSign.Firmar\command' /ve | tr -d '\r' | grep eSign.exe \
    || echo "FALLA: no quedó el clic derecho"
}

"$1"
[ -s /tmp/p/errores.txt ] && { echo "FALLA: errores al correr"; tail -5 /tmp/p/errores.txt; }
echo LISTO

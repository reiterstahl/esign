# eSign en Rust, fase 1

El motor completo de eSign, sin interfaz: avisos vectoriales, firma con tarjeta, GAUDI y Office. Todavía no reemplaza a la
aplicación y no se publica. Trae un programa de consola para probarlo:

- `esign-motor.exe documento.pdf`: firma una copia con la tarjeta, en PAdES B-LTA.
- `esign-motor.exe gaudi documento.pdf`: firma una copia con el teléfono. También `.docx`, `.xlsx` y `.pptx`.
- `esign-motor.exe medir`: mide cuánto tarda en abrir el eSign instalado, mirando la pantalla.

Sin argumentos muestra un menú. `src/main.rs` lista las opciones del aviso: diseño, formato, página y posición.

Falta: PDF cifrados, que se rechazan, y toda la interfaz.

## Compilar y probar

```
./en-docker.sh cargo build --release --target x86_64-pc-windows-gnu
./en-docker.sh cargo build --bins --examples              # lo que usan las pruebas de abajo
pruebas/correr.sh avisos                                  # cada diseño contra la versión en Python
pruebas/correr.sh firma                                   # autoridad propia y token de software
pruebas/correr.sh firma --sinpe                           # con el sello de tiempo real de SINPE
pruebas/correr.sh gaudi                                   # copias y respuestas simuladas de GAUDI
pruebas/correr.sh office                                  # documentos firmados con Apache POI
```

Cada prueba tiene un árbitro que no es el motor: pyHanko, Poppler, qpdf y la versión en Python para los PDF; Apache POI,
Santuario y lxml para Office.

## Decisiones

- La red solo sale a direcciones públicas por http, como en `red_certificados.py`. Los certificados del BCCR publican
  sus listas así; cada respuesta va firmada y se comprueba.
- SHA-1 no se acepta en ninguna firma. Solo identifica al certificado en el pedido OCSP.
- La cadena y la revocación se comprueban antes de usar la tarjeta. El PIN se manda una vez y nunca se reintenta.
- `lopdf` solo lee. Lo que se agrega lo escribe `pdf.rs`, sin tocar los bytes originales ni saltear números de objeto.
- `TstInfo` es propio porque el de `x509-tsp` rechaza las horas con fracción de segundo que permite la RFC 3161.
- Lo que devuelve GAUDI se compara objeto por objeto con la copia que se le dio (`cambios.rs`), tanto lo que se firmó como
  lo que vino después. Python solo compara cómo se ve la página del aviso con lo anterior a la firma.
- La firma de GAUDI se evalúa a la hora que certifica su sello, así que una respuesta se puede volver a comprobar meses
  después. Un certificado revocado se rechaza siempre.
- Las firmas de Office se verifican acá (`office.rs`, `xml.rs`) y no con .NET: es inmediato y funciona en macOS. El lector
  de ZIP es propio para rechazar entradas repetidas, que cada programa resuelve a su manera.
- El Agente GAUDI se abre desde el menú contextual del archivo, por COM y sin PowerShell.

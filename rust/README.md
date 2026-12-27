# eSign en Rust, fase 2

El motor completo de eSign y su ventana nativa. Todavía no reemplaza a la aplicación y no se publica.

- `src/` es el motor: avisos vectoriales, firma con tarjeta, GAUDI y Office. Trae un programa de consola, `esign-motor`.
- `ventana/` es la aplicación, `esign`. La interfaz está en `ventana/ui`, en Slint, y es la misma para Windows y macOS.

La ventana hace lo mismo que la versión en Python: ver y recorrer el PDF, ubicar el aviso, Mi firma, lotes, tarjeta, GAUDI
y Office. Instalada, recibe en una sola ventana los PDF del clic derecho. Falta para reemplazarla: las actualizaciones, con
la firma del canal comprobada antes de instalar, y macOS. Los PDF cifrados se rechazan.

## Compilar y probar

```
pruebas/para-windows.sh --release                         # deja esign.exe en target/programa, junto a pdfium.dll
./en-docker.sh cargo test --workspace
./en-docker.sh cargo build --workspace --bins --examples --features esign/pruebas   # lo que usan las pruebas de abajo
pruebas/correr.sh avisos                                  # cada diseño contra la versión en Python
pruebas/correr.sh firma                                   # autoridad propia y token de software
pruebas/correr.sh firma --sinpe                           # con el sello de tiempo real de SINPE
pruebas/correr.sh gaudi                                   # copias y respuestas simuladas de GAUDI
pruebas/correr.sh office                                  # documentos firmados con Apache POI
pruebas/correr.sh visor                                   # páginas contra pypdfium2, píxel por píxel
pruebas/correr.sh usar tarjeta                            # firma usando la ventana; también gaudi y office
pruebas/ventana.sh target/programa                        # la usa en Wine y deja capturas en target/ventana
```

`pdfium.dll` es la del paquete pypdfium2 que fija `requirements.txt`: hay que copiarla una vez a `target/programa`.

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
- La ventana nunca espera: PDFium vive en su propio hilo, y la tarjeta, la red y GAUDI en otros. Todo vuelve por
  `en_la_ventana`.
- El controlador de la tarjeta se cierra después de cada uso. Si queda abierto, el mismo proceso no puede volver a usarlo.
- Antes de cada firma se vuelve a leer la tarjeta: si no es la que se mostró en pantalla, no se firma.
- Los guiones de la cédula los pone la ventana, y `formularios::cursor` deja el cursor donde estaba.
- La opción `pruebas` permite usar una autoridad y una tarjeta de mentira. Nunca va en lo que se entrega.
- La versión portátil no toca el registro ni se cruza con la instalada.

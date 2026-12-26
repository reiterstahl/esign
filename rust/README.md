# eSign en Rust, fase 0

Prototipo para decidir si eSign pasa a Rust. No reemplaza a la aplicación y no se publica.

- `esign-motor.exe documento.pdf`: firma una copia con la tarjeta, en PAdES B-LTA, con un aviso mínimo.
- `esign-motor.exe medir`: mide cuánto tarda en abrir el eSign instalado, mirando la pantalla.

Todavía no hace: GAUDI, Office, avisos vectoriales, reescribir PDF con huecos ni agregar una segunda firma. Los rechaza.

## Compilar y probar

```
./en-docker.sh cargo build --release --target x86_64-pc-windows-gnu
./en-docker.sh cargo build && pruebas/correr.sh           # autoridad propia y token de software
pruebas/correr.sh --sinpe                                 # con el sello de tiempo real de SINPE
```

`pruebas/firma.py` firma con el binario y lo comprueba con pyHanko en modo estricto, Poppler y qpdf. También revisa que
rechace certificados revocados, raíces desconocidas, sellos de otro pedido y PIN incorrectos.

## Decisiones

- La red solo sale a direcciones públicas por http, como en `red_certificados.py`. Los certificados del BCCR publican
  sus listas así; cada respuesta va firmada y se comprueba.
- SHA-1 no se acepta en ninguna firma. Solo identifica al certificado en el pedido OCSP.
- La cadena y la revocación se comprueban antes de usar la tarjeta. El PIN se manda una vez y nunca se reintenta.
- `lopdf` solo lee. Lo que se agrega lo escribe `pdf.rs`, sin tocar los bytes originales ni saltear números de objeto.
- `TstInfo` es propio porque el de `x509-tsp` rechaza las horas con fracción de segundo que permite la RFC 3161.

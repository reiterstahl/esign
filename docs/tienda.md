# eSign en la Microsoft Store

Se llama **eSign: Firma Digital en Costa Rica**. Una vez instalado, en Windows aparece como «eSign». El paquete lleva el mismo `eSign.exe` que el instalador, que se da cuenta de que vino de la Store y cambia solo esto:

| | Con el instalador | Con la Store |
|---|---|---|
| Versiones nuevas | eSign las descarga de GitHub y comprueba su firma | Las instala la Store. «Acerca de eSign» abre sus actualizaciones |
| Software de tarjeta o Agente GAUDI | Lo revisa el instalador antes de instalar | Lo revisa eSign al abrirse, y ofrece las páginas oficiales |
| «Firmar con eSign», en el clic derecho | Unas claves del registro | Una biblioteca chica, `esign_explorador.dll` |
| Datos | `%LOCALAPPDATA%\eSign` | `LocalState`, la carpeta del paquete. Windows la borra al desinstalar |

## Decisiones

- **Un solo permiso especial, `runFullTrust`.** Lo necesita cualquier programa de Windows clásico.
- **Todo se guarda en `LocalState`,** que es la carpeta del paquete que los demás programas sí ven. Lo que se escribe en el resto de AppData, Windows lo desvía a un lugar que el Agente GAUDI no mira, y no encontraría la copia para firmar.
- **La opción del Explorador es una biblioteca aparte.** Lo que un paquete anota en el registro solo lo ve él, y las opciones que se declaran con el tipo de archivo solo aparecen si eSign es el programa predeterminado para los PDF. La biblioteca no lee los documentos: dice el título y abre eSign con los elegidos. En Windows 11 sale en el menú principal, sin pasar por «Mostrar más opciones».
- **No cambia el programa con el que se abren los PDF.** eSign aparece en «Abrir con».
- **Quien ya usaba el instalador empieza de cero en la Store,** porque son dos carpetas distintas. Conviene desinstalar el otro, para no ver dos veces «Firmar con eSign».
- **El paquete se sube sin firmar.** Lo firma Microsoft al aprobarlo. Esa firma no sirve para el instalador de GitHub.
- **El armado falla** si a `eSign.exe`, `esign_explorador.dll` o `pdfium.dll` le falta alguno de los datos de **Propiedades › Detalles** (lo mira [comprobar-identidad.ps1](../windows/comprobar-identidad.ps1)), o si `eSign.exe` es una compilación de pruebas.

## Armarlo

El trabajo [Tienda](../.github/workflows/tienda.yml) corre con cada PR que toque el paquete o la aplicación, y a mano desde GitHub:

1. Compila igual que para una versión, arma el paquete y le pasa la revisión previa de Microsoft (Windows App Certification Kit).
2. Lo instala en un Windows descartable y lo usa como una persona: con y sin el software de firma, con una tarjeta y un Agente GAUDI de mentira, desde el Explorador, y lo desinstala. La tarjeta y la autoridad de prueba salen del repositorio de Pidi, fijado en una versión.
3. Hace las capturas de la ficha: `es-1` a `es-4` y `en-1` a `en-4`.

El paquete queda en el artefacto `paquete-para-la-tienda`, y las capturas, en `capturas-de-la-tienda`, carpeta `ficha`. Los logos los dibuja [logos.py](../tienda/logos.py).

## Subirlo la primera vez

1. El nombre ya está reservado (30 de diciembre de 2026), y los tres datos de **Product identity** están en [identidad.json](../tienda/identidad.json). No son secretos: van adentro de cualquier paquete.
2. **Probarlo con una firma de verdad:** instalar el paquete en una PC con Windows, firmar un PDF con tarjeta y otro con GAUDI. Nada de lo automático reemplaza esto.
3. Correr el trabajo **Tienda** en `main` y bajar los dos artefactos.
4. Llenar la ficha de una vez: en Partner Center, **Export listing**. Con ese CSV y las capturas, `python3 tienda/ficha.py exportado.csv ficha esign-ficha` arma una carpeta con los textos en [español](../tienda/ficha/es.md) y en [inglés](../tienda/ficha/en.md). Se carga con **Import listings › Import folder**.
5. Completar el resto del envío con lo de abajo.

| Dónde | Qué poner |
|---|---|
| Precio | Gratis |
| Categoría | Productivity |
| Política de privacidad | `https://github.com/reiterstahl/esign/blob/main/README.en.md#privacy-policy` |
| Sitio web | `https://github.com/reiterstahl/esign` |
| Contacto de soporte | `https://github.com/reiterstahl/esign/issues` |
| ¿Accede a información personal? | Sí. Guarda en el equipo el nombre y la identificación de quien firma, y no se los manda a nadie |
| Depende de otro software | Sí: el de Soporte Firma Digital o el Agente GAUDI. La descripción lo dice al principio |
| Clasificación por edades | Es una utilidad: sin violencia, compras, chat ni contenido de otras personas |

### Por qué usa `runFullTrust`

> eSign is a native Win32 desktop application written in Rust. runFullTrust is required to run its Win32 process, load its bundled PDF library (pdfium.dll) and the smart card driver installed by the user (PKCS#11), open the PDF and Office files the user chooses from any folder, save the signed copy next to them, and hand a copy to the Central Bank of Costa Rica's signing agent through its File Explorer menu entry. It runs with the user's normal permissions, never asks for elevation, and installs no services or drivers.

### Notas para quien lo certifica

> eSign signs documents with the national digital signature of Costa Rica. Signing requires a certificate issued by the country's official authority, on a smart card or on a phone, plus the official software, so it can't be fully tested without them. The description says so at the beginning.
>
> What you can test without a certificate:
> 1. Open eSign from the Start menu. It says that the signing software is missing and links to the official pages. Click "Not now".
> 2. Click "Open PDFs" and choose any PDF, or right-click a PDF in File Explorer and choose "Sign with eSign".
> 3. Pick a stamp design, drag it across the page and resize it from its corner.
> 4. Click "Export a sample" at the bottom right. It saves a copy with the stamp, marked as a preview.
> 5. "Continue with the card" explains that no card was found. The original document is never modified.
>
> The language can be changed in About eSign (the "i" button). No account is needed. eSign is an independent, open source project and is not affiliated with the Central Bank of Costa Rica: https://github.com/reiterstahl/esign

## Después

Cada versión nueva: correr el trabajo en `main` y agregar el paquete a un envío nuevo. La versión sale de `VERSION`, y la Store no acepta dos veces el mismo número.

<div align="center">

<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="web/eSign-logo-oscuro.svg">
    <img src="web/eSign-logo.svg" width="300" alt="eSign">
  </picture>
</h1>

**Español** · [English](README.en.md)

**Firmá PDFs y documentos de Office con la firma digital de Costa Rica, con tu tarjeta o desde el teléfono con GAUDI. Para Windows y Mac.**

[![Versión](https://img.shields.io/github/v/release/reiterstahl/esign?style=flat-square&label=versi%C3%B3n&color=1f5138)](https://github.com/reiterstahl/esign/releases/latest) [![Compilación](https://img.shields.io/github/actions/workflow/status/reiterstahl/esign/paquete-windows.yml?branch=main&style=flat-square&label=compilaci%C3%B3n)](https://github.com/reiterstahl/esign/actions/workflows/paquete-windows.yml) ![Windows 10 y 11 de 64 bits](https://img.shields.io/badge/Windows-10%20y%2011%20%C2%B7%2064%20bits-0078D4?style=flat-square) ![macOS 15 o posterior con chip de Apple](https://img.shields.io/badge/macOS-15%2B%20%C2%B7%20chip%20de%20Apple-555555?style=flat-square) ![Firma PAdES B-LTA](https://img.shields.io/badge/firma-PAdES%20B--LTA-F2541B?style=flat-square) [![Licencia GPL 3.0](https://img.shields.io/badge/licencia-GPL%203.0-A42E2B?style=flat-square)](LICENSE)

### [⬇️ Descargar para Windows](https://github.com/reiterstahl/esign/releases/latest/download/Instalar-eSign.exe) · [⬇️ Descargar para Mac](https://github.com/reiterstahl/esign/releases/latest/download/eSign-macOS.dmg)

[Instalación](#instalación) · [Avisos](#avisos-de-firma) · [Office](#firmar-documentos-de-office) · [Cómo firma](#cómo-firma) · [Seguridad](#seguridad-y-privacidad) · [Desarrollo](#desarrollo)

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/editor-oscuro.webp"><img src="docs/img/editor-claro.webp" width="900" alt="Editor de eSign con un contrato abierto y el aviso de firma colocado sobre la línea de firma"></picture>

</div>

## Qué hace

- ⚡ **Abre en 0,2 segundos.** En Windows es un programa nativo, [casi 9 veces más rápido al abrir](#más-rápida-desde-la-20) que la versión anterior.
- 💳 **Firma con tarjeta.** Detecta el lector y el certificado de firma. Solo tenés que ingresar el PIN.
- 📱 **Firma con GAUDI.** Prepara la copia, abre el Agente GAUDI y comprueba el archivo cuando aprobás en el teléfono.
- 🎨 **Aviso visible a tu gusto.** Hay doce diseños vectoriales en tres formatos, o podés usar la imagen de tu firma manuscrita. Los arrastrás y estirás sobre la página, y podés repetirlos en otras con la misma firma.
- ✍️ **También sobre un PDF ya firmado.** Agregás tu firma con tarjeta o con GAUDI y las anteriores siguen válidas. Con tarjeta se ve en la página; con GAUDI queda en el panel de firmas.
- 🕒 **Validez en el tiempo.** Al firmar con tarjeta, el PDF guarda los sellos de tiempo del SINPE y los datos para verificar la firma años después.
- 📄 **El original no se toca.** eSign siempre guarda una copia nueva y nunca reemplaza un archivo existente.
- 🖱️ **Desde el Explorador.** En Windows, hacé clic derecho en uno o varios PDF y elegí **Firmar con eSign**.
- 🗂️ **Lo último que firmaste, a mano.** La pantalla de inicio lista tus documentos recientes para volver a abrirlos. La lista queda solo en tu equipo, y podés borrarla o apagarla.
- 🌐 **En español y en inglés.** Sigue el idioma de tu sistema, y lo podés cambiar en **Acerca de eSign**. El aviso que queda en el documento va siempre en español.
- 🔄 **Se actualiza sola.** En Windows descarga la versión nueva en segundo plano y la aplica la próxima vez que la abrís. En Mac te avisa cuando hay una.

<div align="center">
<img src="docs/img/demo.webp" width="820" alt="Demostración: el aviso se arrastra por la página, cambia de formato al estirarlo y cambia de diseño desde el panel, y la ventana pasa a tema oscuro">
<br><br>
<picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/inicio-oscuro.webp"><img src="docs/img/inicio-claro.webp" width="820" alt="Pantalla de inicio de eSign: el botón para abrir PDFs, la tarjeta conectada y la lista de los últimos documentos firmados"></picture>
</div>

### Más rápida desde la 2.0

En Windows, eSign 2.0 se reescribió en Rust. Así cambió la apertura en la misma PC:

| | 1.3.8 | 2.0 | Mejora |
| --- | ---: | ---: | --- |
| Lista para usar | 1,70 s | **0,19 s** | casi 9 veces más rápido |
| Memoria | 354 MB | **17 MB** | 95 % menos |
| Instalador | 61 MB | **27 MB** | 55 % menos |

<sub>Tiempo y memoria: mediana de 10 aperturas después de la primera, medidas desde afuera de la aplicación hasta que se ve la pantalla de inicio. En otro equipo los números cambian. El tiempo de firmar depende de la tarjeta, del sello de tiempo o de GAUDI, y no está incluido.</sub>

## Avisos de firma

Cada diseño toma su forma de un dato de la firma. El texto del aviso se puede seleccionar en el PDF.

<table>
  <tr>
    <td width="50%"><img src="docs/img/aviso-roseta.webp" alt="Aviso Roseta en formato estándar, franja y cuadro"><br><b>Roseta</b><br>Nace del nombre y la identificación. Es igual en todas las firmas de una persona.</td>
    <td width="50%"><img src="docs/img/aviso-mosaico.webp" alt="Aviso Mosaico en formato estándar, franja y cuadro"><br><b>Mosaico</b><br>Nace de la huella SHA-256 del PDF antes de firmarlo.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/aviso-dial.webp" alt="Aviso Dial en formato estándar, franja y cuadro"><br><b>Dial</b><br>Marca la hora en un reloj de 24 horas.</td>
    <td width="50%"><img src="docs/img/aviso-trazo.webp" alt="Aviso Trazo en formato estándar, franja y cuadro"><br><b>Trazo</b><br>Nace de las letras del nombre. No lleva fondo.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/aviso-mandelbrot.webp" alt="Aviso Mandelbrot en formato estándar, franja y cuadro"><br><b>Mandelbrot</b><br>Nace de la huella del PDF, que elige un rincón del conjunto, el acercamiento y los colores.</td>
    <td width="50%"><img src="docs/img/aviso-julia.webp" alt="Aviso Julia en formato estándar, franja y cuadro"><br><b>Julia</b><br>Nace del nombre y la identificación. Es igual en todas las firmas de una persona. No lleva fondo.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/aviso-helecho.webp" alt="Aviso Helecho en formato estándar, franja y cuadro"><br><b>Helecho</b><br>Una fronda fractal que nace del nombre y la identificación. No lleva fondo.</td>
    <td width="50%"><img src="docs/img/aviso-carreta.webp" alt="Aviso Carreta en formato estándar, franja y cuadro"><br><b>Carreta</b><br>Una rueda de carreta típica, pintada según el nombre y la identificación.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/aviso-cielo.webp" alt="Aviso Cielo en formato estándar, franja y cuadro"><br><b>Cielo</b><br>El cielo de San José en el momento de la firma, aunque sea de día. Con GAUDI usa la hora de la solicitud.</td>
    <td width="50%"><img src="docs/img/aviso-pulso.webp" alt="Aviso Pulso en formato estándar, franja y cuadro"><br><b>Pulso</b><br>Una barra por cada dígito de la huella SHA-256 del PDF. Las rojas son los ocho dígitos que el aviso escribe.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/aviso-linea.webp" alt="Aviso Línea en formato estándar, franja y cuadro"><br><b>Línea</b><br>Una línea de firma discreta que ondula según la huella SHA-256 del PDF. No lleva fondo.</td>
    <td width="50%"><img src="docs/img/aviso-sello.webp" alt="Aviso Sello en formato estándar, franja y cuadro"><br><b>Sello</b><br>Un sello fino con las iniciales. Sus marcas nacen del nombre y la identificación, y es igual en todas las firmas de una persona. No lleva fondo.</td>
  </tr>
</table>

### Mi firma

Con **Cargar mi firma**, debajo de los diseños, podés usar la imagen de tu firma manuscrita: un PNG con fondo transparente o un JPG con fondo blanco, de al menos 800 × 200 px. La vista previa muestra los tres formatos. En el estándar elegís si la firma va arriba o a la izquierda, y en todos podés ajustar su tamaño y su posición dentro de su espacio.

El nombre, la identificación y la fecha los escribe siempre eSign: con tarjeta salen del certificado, y con GAUDI, de los datos de la firma. Los datos nunca quedan tapados por la imagen. eSign vuelve a guardar la imagen sin metadatos, le quita el fondo y la deja solo en tu equipo, en la carpeta de datos de eSign.

Los formatos son **estándar**, **franja** y **cuadro**. Al estirar el aviso desde la esquina, eSign elige el que mejor calza. La razón de la firma solo se muestra en el formato estándar, al firmar con tarjeta.

| Acción | Con el teclado |
| --- | --- |
| Abrir un PDF | <kbd>Ctrl</kbd> + <kbd>O</kbd> |
| Mover el aviso seleccionado | <kbd>←</kbd> <kbd>↑</kbd> <kbd>→</kbd> <kbd>↓</kbd> |
| Cambiar su tamaño | <kbd>Mayús</kbd> + flechas |

**Exportar una muestra** guarda una copia sin firmar, con el aviso marcado como «Vista previa», para revisar cómo queda.

Desde eSign 1.0.2, un complemento de aviso personal aparece en **Elegí tu aviso** si su archivo `aviso-personal.json` está en `%LOCALAPPDATA%\eSign`. Las actualizaciones de eSign conservan ese archivo.

### El aviso en varios lugares

Si te piden la firma visible en más de una página, elegí el aviso, tocá **Repetir el aviso** y decí en qué página va el otro. Cada uno se mueve y se estira por su cuenta, y **Quitar este** saca el que sobra. Funciona con tarjeta y con GAUDI.

La firma sigue siendo **una sola** y protege el documento completo: el PIN se pone una vez y el validador muestra una firma. El primer aviso es el recuadro de la firma, y los demás se dibujan en las páginas antes de firmar. Por eso no se puede repetir en un PDF que ya tiene una firma: la anterior saldría alterada.

## Instalación

1. **Instalá el software oficial** para la forma de firmar que vayas a usar:

   | Para firmar con | Necesitás |
   | --- | --- |
   | 💳 Tarjeta | Lector y controladores de [Soporte Firma Digital](https://edigital.soportefirmadigital.com/sfdj/index?lang=es). El portal pide la serie de la tarjeta. |
   | 📱 GAUDI | Agente GAUDI, disponible en el [sitio del Banco Central](https://www.bccr.fi.cr/cr/es/firma-digital/certificados-de-personas-fisicas.html). |

2. **Descargá y abrí [`Instalar-eSign.exe`](https://github.com/reiterstahl/esign/releases/latest/download/Instalar-eSign.exe).** Incluye todo lo demás y agrega eSign al menú Inicio de tu cuenta.

Si el instalador no encuentra un controlador compatible ni el Agente GAUDI, te ofrece abrir el portal oficial. Después de instalar lo que falta, volvé a ejecutarlo.

El instalador también agrega **Firmar con eSign** al clic derecho de los PDF en el Explorador, y eSign a **Abrir con**. En Windows 11 la entrada está en **Mostrar más opciones**. No cambia el programa con el que se abren tus PDF. Al desinstalar eSign se quitan las dos.

En **Acerca de eSign** (el botón ⓘ de la barra), eSign consulta si hay una versión nueva. Con **Descargar e instalar** la baja, y con **Reiniciar para instalar** se cierra, se actualiza y vuelve a abrirse. Si desactivás **Instalar actualizaciones automáticamente**, eSign no descarga nada por su cuenta, pero te sigue avisando en ese diálogo.

### Si Microsoft Defender marca eSign

Microsoft Defender marcó eSign 1.3.1 como `Trojan:Win32/Bearfoos.A!ml` en algunos equipos, y una compilación de prueba de la 2.2.0 como `Trojan:Win32/Wacatac.B!ml`. **Son falsos positivos.** El `!ml` indica que lo marcó un modelo automático, no que encontró código malicioso. Le pasa a muchos programas libres sin firma de código, y cada versión nueva llega sin historial en Microsoft.

- Los archivos bloqueados eran exactamente los que compila GitHub Actions desde el código de este repositorio, que podés revisar completo.
- Se reportaron a Microsoft como falsos positivos.
- Desde la **2.0.0**, eSign para Windows es un programa nativo escrito en Rust y ya no usa PyInstaller, el empaquetador que comparten muchos programas marcados por error.
- Desde la **2.2.0**, el instalador y `eSign.exe` traen todos sus datos: qué son, de quién y qué versión. Los ves en **Propiedades › Detalles**.

Si te pasa:

1. Descargá eSign solo desde la [página de versiones](https://github.com/reiterstahl/esign/releases) de este repositorio.
2. En **Seguridad de Windows › Protección contra virus y amenazas › Historial de protección**, abrí la alerta de eSign y elegí **Restaurar** o **Permitir en el dispositivo**.
3. Si tenías la versión en cuarentena, ejecutá de nuevo [`Instalar-eSign.exe`](https://github.com/reiterstahl/esign/releases/latest/download/Instalar-eSign.exe). Se conservan tus datos, tu aviso y Mi firma.
4. Si querés ayudar, reportalo también como falso positivo en el [portal de Microsoft](https://www.microsoft.com/en-us/wdsi/filesubmission), con el nombre de la detección. Cuantos más reportes, antes se corrige.

Si Defender marca una versión nueva, abrí un [issue](https://github.com/reiterstahl/esign/issues) con el nombre de la detección.

### En Mac

eSign para Mac necesita un Mac con chip de Apple (M1 o posterior) y macOS 15 o posterior. Por ahora firma PDF; los documentos de Office se firman solo en Windows.

1. **Instalá el software oficial**: el instalador **Usuarios MAC** de [Soporte Firma Digital](https://edigital.soportefirmadigital.com/sfdj/index?lang=es). Trae el controlador de la tarjeta y el Agente GAUDI.
2. **Descargá [`eSign-macOS.dmg`](https://github.com/reiterstahl/esign/releases/latest/download/eSign-macOS.dmg)**, abrilo y arrastrá eSign a **Aplicaciones**.
3. **La primera vez**, macOS no deja abrirlo porque eSign no está notarizado por Apple. Abrí eSign y cerrá el aviso. Después, en **Configuración del Sistema › Privacidad y seguridad**, hacé clic en **Abrir de todos modos** y confirmá. Es un paso único.

Con GAUDI, el Agente para Mac no recibe archivos de otras aplicaciones. eSign prepara una copia con el aviso y la muestra en el Finder; en el agente elegís **Firmar**, arrastrás esa copia, aprobás en el teléfono y la guardás en la misma carpeta. eSign la comprueba y deja la copia firmada junto al original.

En Mac, eSign no se actualiza solo: **Acerca de eSign** avisa cuando hay una versión nueva y abre la página de descarga.

## Firmar varios PDFs

Seleccioná varios archivos al abrir o usá **Agregar PDFs**. En el Explorador también podés seleccionar varios PDF y elegir **Firmar con eSign**: si eSign ya está abierto, los suma a esa ventana. Elegí cada documento en la lista, ubicá su aviso en la página que querás y pulsá **Guardar posición**. Cuando todos estén listos, elegí tarjeta o GAUDI y pulsá **Firmar todos**.

Con tarjeta ingresás el PIN una vez. Con GAUDI, conectate al seleccionar ese método. Aprobá cada PDF en el teléfono, cerrá el aviso de éxito del Agente y elegí **Enviar el siguiente PDF**. Cada copia firmada se guarda junto a su PDF original.

Al terminar, **Regresar** conserva los PDFs y sus posiciones. Si se interrumpió el lote, podés reanudar los pendientes o cambiar de método para volver a firmar todos. **Nuevo** abre una sesión vacía y **Salir** cierra eSign.

## Firmar documentos de Office

1. Pulsá **Office** en la barra de eSign y elegí un archivo de Word (`.docx`), Excel (`.xlsx`) o PowerPoint (`.pptx`).
2. Revisá el nombre y la identificación del certificado. Con la tarjeta conectada, completá la firma en el Agente GAUDI de Windows. Para aprobarla desde el teléfono, retirala antes de pulsar **Enviar copia a GAUDI**.
3. eSign comprueba la firma nativa, la identidad del certificado y el contenido del documento. Si GAUDI guardó el resultado en otro lugar, usá **Elegir copia firmada**. El resultado `-firmado` queda junto al original.

Los tres formatos requieren el **Agente GAUDI**. Podés ver la firma invisible desde **Archivo → Información → Ver firmas** en Office de escritorio. [Guía de Microsoft para consultar las firmas](https://support.microsoft.com/en-us/office/security-privacy/view-digital-signature-and-certificate-details).

## Cómo firma

### 💳 Con tarjeta

<table>
  <tr>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/tarjeta-1-oscuro.webp"><img src="docs/img/tarjeta-1-claro.webp" width="270" alt="Paso 1: revisar los datos del certificado e ingresar el PIN"></picture><br><b>1.</b> Ingresá el PIN</td>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/tarjeta-2-oscuro.webp"><img src="docs/img/tarjeta-2-claro.webp" width="270" alt="Paso 2: eSign firma y pide el sello de tiempo"></picture><br><b>2.</b> eSign firma y pide el sello</td>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/tarjeta-3-oscuro.webp"><img src="docs/img/tarjeta-3-claro.webp" width="270" alt="Paso 3: la copia firmada está lista"></picture><br><b>3.</b> Abrí o validá la copia</td>
  </tr>
</table>

```mermaid
sequenceDiagram
    actor P as Persona
    participant E as eSign
    participant T as Tarjeta
    participant C as Servicios del certificado
    participant S as TSA del SINPE

    P->>E: Coloca el aviso e ingresa el PIN
    E->>C: Consulta la cadena y la revocación
    C-->>E: Datos de validación
    E->>T: Pide firmar la huella del documento
    T-->>E: Firma (la clave no sale de la tarjeta)
    E->>S: Pide el sello de tiempo de la firma
    S-->>E: Sello de tiempo
    E->>E: Guarda los datos de validación en el PDF
    E->>S: Pide el sello del documento completo
    S-->>E: Sello de archivo
    E-->>P: contrato-firmado.pdf
```

### 📱 Con GAUDI

<table>
  <tr>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/gaudi-1-oscuro.webp"><img src="docs/img/gaudi-1-claro.webp" width="270" alt="Paso 1: confirmar el nombre y la identificación del certificado"></picture><br><b>1.</b> Confirmá tus datos</td>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/gaudi-2-oscuro.webp"><img src="docs/img/gaudi-2-claro.webp" width="270" alt="Paso 2: aprobar la firma en el teléfono"></picture><br><b>2.</b> Aprobá en el teléfono</td>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/gaudi-3-oscuro.webp"><img src="docs/img/gaudi-3-claro.webp" width="270" alt="Paso 3: eSign comprobó la copia firmada y muestra la hora oficial"></picture><br><b>3.</b> eSign comprueba la copia</td>
  </tr>
</table>

```mermaid
sequenceDiagram
    actor P as Persona
    participant E as eSign
    participant G as Agente GAUDI
    participant M as Teléfono

    P->>E: Coloca el aviso y confirma sus datos
    E->>E: Prepara una copia con el aviso
    E->>G: Abre la acción de firma
    G->>M: Envía la solicitud
    P->>M: Aprueba
    M-->>G: Aprobación
    G-->>E: PDF firmado en la carpeta de la solicitud
    E->>E: Comprueba firma, identidad, sello y aviso
    E-->>P: contrato-firmado-gaudi.pdf
```

- **Conectate en el Agente GAUDI** cuando elijas ese método. Retirá la tarjeta para que GAUDI pida la aprobación en el teléfono.
- **Si GAUDI no se abre**, eSign te muestra la ruta exacta de la copia para elegirla desde el Agente.
- **Si GAUDI guardó la copia en otro lugar**, usá **Elegir el archivo firmado**.
- **Si venció la solicitud**, cerrala en el Agente y elegí **Reconectar y reenviar**. eSign comprueba si ya llegó una copia firmada antes de reenviar.
- **Para consultar el certificado en Acrobat**, pulsá el aviso para abrir el panel de firmas. Elegí la firma y abrí los detalles del certificado.
- **La hora del aviso es la de la solicitud.** La hora oficial queda en el sello del PDF y se muestra al terminar.
- **En un PDF que ya tiene una firma**, la tuya va sin aviso visible, porque dibujarlo alteraría la anterior. eSign le entrega a GAUDI el PDF intacto, y tu firma queda en el panel de firmas. Si querés que se vea en la página, con su representación gráfica, firmá con la tarjeta.

<details>
<summary><b>Compatibilidad con Acrobat</b></summary>
<br>

Esta opción aparece en los PDF con etiquetas de accesibilidad y viene activada. Reescribe la copia sin esas etiquetas antes de que GAUDI la firme, porque Acrobat puede marcar el sello de tiempo como un cambio posterior. Desmarcala si necesitás conservar las etiquetas en ese documento.

</details>

## Seguridad y privacidad

| Qué | Cómo lo trata eSign |
| --- | --- |
| **PIN** | Se usa para abrir la sesión con la tarjeta. No se guarda ni aparece en los mensajes de error. |
| **Documento** | Al firmar un PDF directamente con tarjeta, eSign solicita los sellos de tiempo con huellas y consulta el estado del certificado. Para Office y para la firma móvil de PDFs, se entrega una copia al Agente GAUDI. |
| **Confianza** | La cadena del certificado debe llegar a la [raíz nacional SHA-2](https://www.bccr.fi.cr/cr/es/firma-digital/informacion-general/certificados-de-la-autoridad-certificadora-ca.html), incluida en la aplicación, y la revocación siempre se comprueba. |
| **Archivo de salida** | Se publica completo o no se publica. Un error a medio camino no deja un PDF incompleto. |
| **Mi firma** | La imagen se guarda solo en tu equipo, sin metadatos. El nombre, la identificación y la fecha del aviso los escribe siempre eSign. |

### Política de privacidad

eSign no tiene cuentas, anuncios ni estadísticas, y no usa un servidor propio: **quienes hacen eSign no reciben tus documentos ni tus datos.** Vale para todas sus ediciones: el instalador, la portátil, la de Mac y la de la Microsoft Store.

**Qué guarda.** Solo en tu equipo: el nombre y la identificación de la última firma verificada con GAUDI, la lista de lo último que firmaste, la imagen de Mi firma si la cargaste, y tus preferencias. El detalle está en [Qué guarda eSign en tu equipo](#guarda). La lista se borra o se apaga desde la pantalla de inicio, y lo demás, borrando la carpeta de datos. En la edición de la Microsoft Store, Windows borra todo al desinstalarla.

**Con qué se comunica, y para qué:**

| Servicio | Cuándo | Qué recibe |
| --- | --- | --- |
| Los que indica tu certificado, del Banco Central de Costa Rica | Al firmar con tarjeta y al comprobar una firma | El número de serie del certificado que se consulta. No reciben el documento. |
| Sello de tiempo del SINPE | Al firmar un PDF con tarjeta | Una huella SHA-256, de la que no se puede recuperar el documento. |
| Agente GAUDI, instalado en tu equipo | Al firmar desde el teléfono o un documento de Office | Una copia del documento. Lo que hace con ella depende de ese programa, que es del Banco Central. |
| GitHub | Al buscar versiones nuevas, en el instalador y en Mac | Lo que recibe cualquier sitio que visitás, como tu dirección IP. La edición de la Microsoft Store no lo usa. |

Si tenés una duda o encontrás un problema, abrí un [issue](https://github.com/reiterstahl/esign/issues), sin adjuntar documentos ni datos personales.

### Cómo comprueba lo que devuelve GAUDI

Antes de aceptar una copia de GAUDI, eSign comprueba que:

- [x] empiece con los mismos bytes del PDF que preparó;
- [x] la firma sea íntegra, válida y de confianza;
- [x] el nombre y la identificación del certificado coincidan con los del aviso;
- [x] tenga un sello de tiempo verificable;
- [x] la página del aviso se vea exactamente igual que antes de firmar.

Si Microsoft Defender marca eSign como amenaza, leé [qué hacer con ese falso positivo](#si-microsoft-defender-marca-esign).

Para una comprobación independiente, usá el [validador del Banco Central](https://www.centraldirecto.fi.cr/Sitio/FVA_ValidarDocumentoPublico/ValidarDocumentoPublico). La pantalla final tiene un botón que lo abre.

<details>
<summary><b id="guarda">Qué guarda eSign en tu equipo</b></summary>
<br>

Los datos quedan en tu cuenta: `%LOCALAPPDATA%\eSign` en Windows y `~/Library/Application Support/eSign` en Mac. La edición de la Microsoft Store usa la carpeta `LocalState` de su paquete, en `%LOCALAPPDATA%\Packages`.

| Archivo | Contenido |
| --- | --- |
| `identidad.json` | Nombre e identificación de la última firma verificada con GAUDI |
| `preferencias.json` | Diseño del aviso, tema, idioma y forma de firmar |
| `recientes.json` | Los últimos 30 documentos firmados que muestra la pantalla de inicio: ruta, fecha y método. Se borra o se apaga desde esa pantalla. |
| `mi-firma.png`, `mi-firma.json` | La imagen de **Mi firma** y su ubicación en el aviso, si la cargaste |
| `avisos.json` | Si ya viste la explicación del permiso de red local (Mac) |
| `instancia.lock`, `actualizacion.lock` | Evitan abrir eSign dos veces o actualizarlo dos veces a la vez |
| `GAUDI\` | Copias de trabajo que eSign elimina al completar la firma. Al abrir la aplicación instalada, eSign elimina las copias de más de 24 horas cuyo nombre y contenido coinciden con la huella guardada en `.esign`. Conserva respuestas modificadas y copias de versiones anteriores sin esa marca. En Mac están en `~/eSign/GAUDI`, una carpeta que el Agente GAUDI puede ver. |
| `actualizaciones.json` | Preferencia de actualizaciones automáticas (Windows) |
| `actualizacion-verificada.json` | El manifiesto firmado de la versión descargada, que se comprueba otra vez antes de instalarla (Windows) |
| `actualizaciones.log` | Errores al descargar actualizaciones (Windows) |

</details>

## Para leer PDF: Pidi

[**Pidi**](https://pidi.centeran.com/es/) es un lector de PDF sencillo y liviano para Windows, hecho por el mismo autor. También es software libre.

| Si querés… | Usá |
|---|---|
| Leer, buscar, copiar o imprimir un PDF | **Pidi** |
| Ver quién firmó un PDF y si cambió después de la firma | **Pidi** |
| Firmar un PDF de vez en cuando, mientras lo leés | **Pidi**, con su complemento optativo de firma, que usa el motor de eSign |
| Firmar varios PDF juntos, repetir el aviso en varios lugares o firmar documentos de Office | **eSign** |
| Firmar en Mac | **eSign** |

Son programas independientes: ninguno necesita al otro ni lo instala. [Sitio de Pidi](https://pidi.centeran.com/es/) · [Código en GitHub](https://github.com/reiterstahl/pidi/blob/main/README.es.md)

## Desarrollo

### Arquitectura

eSign es un programa nativo en Rust, en [`rust/`](rust), y es el mismo para Windows y Mac. La ventana usa Slint y las páginas las dibuja PDFium.

La versión anterior, en Python, sigue en el repositorio como árbitro de las pruebas: los avisos se comparan entre las dos, y pyHanko valida cada firma.

```mermaid
flowchart TB
    subgraph W["Windows y Mac · Rust"]
        ventana["rust/ventana<br>interfaz y operaciones"]
        motor["rust/src<br>avisos, PAdES, GAUDI y Office"]
    end

    subgraph EXT["Firma digital de Costa Rica"]
        tarjeta["Tarjeta · PKCS#11"]
        tsa["TSA del SINPE"]
        gaudi["Agente GAUDI"]
    end

    ventana --> motor
    motor --> tarjeta & tsa & gaudi
```

| Ruta | Contenido |
| --- | --- |
| [`rust/src/`](rust/src) | El motor: avisos vectoriales, tarjeta, sellos de tiempo, GAUDI y Office |
| [`rust/ventana/`](rust/ventana) | La aplicación de Windows y de Mac, su interfaz y las actualizaciones |
| [`rust/pruebas/`](rust/pruebas) | Pruebas del motor y de la ventana, con árbitros independientes |
| [`firma_app.py`](firma_app.py) | Ventana de la versión en Python, que ya no se publica y sirve para comparar en las pruebas |
| [`firmar_pdf.py`](firmar_pdf.py), [`firma_visible.py`](firma_visible.py) | Firma con tarjeta, sellos de tiempo y uso desde la terminal |
| [`firma_movil.py`](firma_movil.py), [`gaudi_etiquetas.py`](gaudi_etiquetas.py) | Preparación de la copia para GAUDI y comprobación de la respuesta |
| [`firma_office.py`](firma_office.py) | Firmas nativas en Word, Excel y PowerPoint |
| [`aviso_dibujo.py`](aviso_dibujo.py) y los demás `aviso_*.py` | Diseños, geometría y ubicación del aviso |
| [`firma_propia.py`](firma_propia.py) | Limpieza, validación y guardado de la imagen de **Mi firma** |
| [`plataforma.py`](plataforma.py), [`inicio_macos.py`](inicio_macos.py) | Lo propio de Mac en la versión en Python |
| [`datos/`](datos), [`web/`](web) | Estrellas del aviso Cielo, logos, fuentes e interfaz de la versión en Python |
| [`windows/`](windows) | Empaquetado, instalador y prueba de actualización de Windows |
| [`tienda/`](tienda) | El paquete y la ficha de la [Microsoft Store](docs/tienda.md) |
| [`macos/`](macos) | Empaquetado del `.dmg`, su prueba y el diagnóstico de Mac |

### Abrir desde el código

En Windows necesitás [Rust](https://rustup.rs) y las herramientas de compilación de C++ de Visual Studio. La ventana busca `pdfium.dll` junto al ejecutable, y `empaquetar.ps1` la descarga y deja todo listo en `dist\eSign`:

```powershell
git clone https://github.com/reiterstahl/esign.git
cd esign
.\windows\empaquetar.ps1
.\dist\eSign\eSign.exe .\documento.pdf
```

En [`rust/README.md`](rust/README.md) está cómo compilarla desde Linux y correr sus pruebas.

En Mac necesitás un chip de Apple, [Rust](https://rustup.rs), las herramientas de línea de comandos de Xcode y Python 3 con pip, que solo descarga PDFium y reúne las licencias:

```bash
bash macos/empaquetar.sh
open dist/eSign.app
```

<details>
<summary><b>Firmar desde la terminal</b></summary>
<br>

`firmar_pdf.py` firma con tarjeta sin abrir la ventana y sin aviso visible. Python debe tener la misma arquitectura que el controlador. El primer comando muestra las etiquetas que usa el segundo, y el PIN se pide en la terminal.

```powershell
$modulo = 'C:\Program Files\Smart Card Middleware\bin\idoPKCS.dll'
.\.venv\Scripts\python.exe .\firmar_pdf.py tarjetas --modulo $modulo

.\.venv\Scripts\python.exe .\firmar_pdf.py firmar .\documento.pdf .\documento-firmado.pdf `
  --modulo $modulo --token 'Etiqueta de la tarjeta' --certificado 'Etiqueta del certificado de firma' `
  --raiz .\certificados\raiz-nacional-cr.pem --razon 'He revisado este documento'
```

Elegí el certificado de **firma** de la tarjeta. Si la clave tiene otra etiqueta, indicala con `--clave`. Para agregar certificados intermedios, usá `--cadena` una vez por archivo.

</details>

<details>
<summary><b>Crear los paquetes</b></summary>
<br>

Con Rust, Python 3.11 y el SDK de .NET. Python solo descarga PDFium y reúne las licencias:

```powershell
.\windows\empaquetar.ps1
.\windows\empaquetar-instalador.ps1
```

El primer comando crea `dist\eSign-Windows.zip`, la versión portátil. El segundo deja el instalador y los archivos del canal de actualización en `dist\velopack`.

En Mac:

```bash
bash macos/empaquetar.sh
```

Crea `dist/eSign.app` con firma local y `dist/eSign-macOS.dmg`.

</details>

<details>
<summary><b>Cambiar una dependencia</b></summary>
<br>

Las versiones se eligen en `requirements.in` (y PyInstaller en `requirements-empaquetar.in`). `requirements.txt` y `requirements-empaquetar.txt` son lockfiles con todas las dependencias, para Windows y Mac, y el hash de cada archivo: pip rechaza cualquier paquete que no coincida. Después de cambiar una versión, regeneralos con [uv](https://docs.astral.sh/uv/) usando el comando que figura al principio de cada uno, en ese orden. Las pruebas avisan si quedaron desactualizados.

</details>

### Publicar una versión

```mermaid
flowchart LR
    v["Cambiar VERSION y<br>rust/ventana/Cargo.toml"] --> p["Push a main"]
    p --> ci["GitHub Actions<br>empaqueta y prueba"]
    ci --> r["GitHub Release"]
    r --> d["eSign la descarga<br>en segundo plano"]
    d --> a["Se aplica al<br>volver a abrir"]
```

En cada push a `main`, GitHub Actions crea el ZIP portátil y el instalador, y prueba en un Windows limpio la actualización desde la 1.3.8 y entre dos versiones nuevas. Después, un trabajo aparte firma el manifiesto y otro comprueba esa firma con la aplicación empaquetada.

La publicación es manual. Esperá a que termine **verificar** y adjuntá estos archivos de la misma compilación a un release:

- `Instalar-eSign.exe`
- `releases.win.json`, `releases.win.json.sigstore.json` y el paquete `*.nupkg`, los tres del artefacto **Actualizaciones-eSign**. **Canal-sin-firmar** es un paso intermedio y no se publica
- `eSign-macOS.dmg`, del workflow **eSign para macOS** del mismo commit

El actualizador acepta el manifiesto firmado por el workflow de Windows de `main` y comprueba el SHA-256 del paquete antes de aplicarlo. Creá el release como borrador, adjuntá todos los archivos y publicalo al final. La opción **Enable release immutability** del repositorio protege las versiones nuevas una vez publicadas.

El ZIP portátil es opcional y no se actualiza solo. En Mac, **Acerca de eSign** solo anuncia una versión publicada (no un borrador ni una versión previa) que traiga `eSign-macOS.dmg`.

## Licencia

Copyright © 2026 Rolando QR

eSign es software libre. Podés usarlo, estudiarlo, modificarlo y compartirlo según la [Licencia Pública General de GNU, versión 3](LICENSE) (`GPL-3.0-only`). Si distribuís eSign o una versión modificada, tenés que hacerlo con esta misma licencia y ofrecer el código fuente. Se entrega sin ninguna garantía.

Las fuentes de [`web/fuentes`](web/fuentes) conservan su propia licencia, la SIL Open Font License. Las líneas de constelaciones de [`datos/cielo.json`](datos/cielo.json) vienen de [d3-celestial](https://github.com/ofrohn/d3-celestial) y conservan su [licencia BSD](datos/LICENCIA-d3-celestial.txt). Las estrellas vienen del Yale Bright Star Catalogue.

---

<div align="center">
Las capturas usan una persona y un documento ficticios.
</div>

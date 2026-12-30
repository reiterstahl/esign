<div align="center">

<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="web/eSign-logo-oscuro.svg">
    <img src="web/eSign-logo.svg" width="300" alt="eSign">
  </picture>
</h1>

[Español](README.md) · **English**

**Sign PDFs and Office documents with Costa Rica's national digital signature, using your smart card or your phone with GAUDI. For Windows and Mac.**

[![Version](https://img.shields.io/github/v/release/reiterstahl/esign?style=flat-square&label=version&color=1f5138)](https://github.com/reiterstahl/esign/releases/latest) [![Build](https://img.shields.io/github/actions/workflow/status/reiterstahl/esign/paquete-windows.yml?branch=main&style=flat-square&label=build)](https://github.com/reiterstahl/esign/actions/workflows/paquete-windows.yml) ![Windows 10 and 11, 64-bit](https://img.shields.io/badge/Windows-10%20and%2011%20%C2%B7%2064--bit-0078D4?style=flat-square) ![macOS 15 or later with an Apple chip](https://img.shields.io/badge/macOS-15%2B%20%C2%B7%20Apple%20chip-555555?style=flat-square) ![PAdES B-LTA signature](https://img.shields.io/badge/signature-PAdES%20B--LTA-F2541B?style=flat-square) [![GPL 3.0 license](https://img.shields.io/badge/license-GPL%203.0-A42E2B?style=flat-square)](LICENSE)

### [⬇️ Download for Windows](https://github.com/reiterstahl/esign/releases/latest/download/Instalar-eSign.exe) · [⬇️ Download for Mac](https://github.com/reiterstahl/esign/releases/latest/download/eSign-macOS.dmg)

[Installation](#installation) · [Stamps](#signature-stamps) · [Office](#signing-office-documents) · [How it signs](#how-it-signs) · [Security](#security-and-privacy) · [Development](#development)

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/editor-oscuro.webp"><img src="docs/img/editor-claro.webp" width="900" alt="The eSign editor with a contract open and the signature stamp placed on the signature line"></picture>

</div>

> [!NOTE]
> eSign follows your system's language: English or Spanish. You can also choose one in **About eSign**. The stamp and the reason for signing always go on the document in Spanish.

## What it does

- ⚡ **Opens in 0.2 seconds.** On Windows it is a native program that opens [almost 9 times faster](#faster-since-20) than the previous version.
- 💳 **Signs with your card.** It finds the reader and the signing certificate. You only enter your PIN.
- 📱 **Signs with GAUDI.** It prepares the copy, opens the GAUDI Agent, and checks the file once you approve on your phone.
- 🎨 **A visible stamp, your way.** Choose from twelve vector designs in three formats, or use an image of your handwritten signature. Drag and resize the stamp on the page, and repeat it on other pages with the same signature.
- ✍️ **Works on PDFs that are already signed.** Add your signature with your card or GAUDI, and the earlier ones stay valid. With a card, yours shows on the page; with GAUDI, it appears in the signature panel.
- 🕒 **Valid over time.** When you sign with a card, the PDF keeps the SINPE timestamps and the data needed to verify the signature years later.
- 📄 **Your original is never touched.** eSign always saves a new copy and never replaces an existing file.
- 🖱️ **From File Explorer.** On Windows, right-click one or more PDFs and choose **Sign with eSign**.
- 🗂️ **Your latest signed documents at hand.** The home screen lists recent documents so you can open them again. The list stays on your computer, and you can clear it or turn it off.
- 🌐 **In English and Spanish.** It follows your system's language, and you can change it in **About eSign**.
- 🔄 **Updates itself.** On Windows it downloads the new version in the background and applies it the next time you open it. On Mac it tells you when there is one.

<div align="center">
<img src="docs/img/demo.webp" width="820" alt="Demo: the stamp is dragged across the page, changes format as it is resized, and changes design from the panel; then the window switches to the dark theme">
<br><br>
<picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/inicio-oscuro.webp"><img src="docs/img/inicio-claro.webp" width="820" alt="The eSign home screen: the button to open PDFs, the connected card, and the list of recently signed documents"></picture>
</div>

### Faster since 2.0

On Windows, eSign 2.0 was rewritten in Rust. This is how opening it changed on the same PC:

| | 1.3.8 | 2.0 | Improvement |
| --- | ---: | ---: | --- |
| Ready to use | 1.70 s | **0.19 s** | almost 9 times faster |
| Memory | 354 MB | **17 MB** | 95% less |
| Installer | 61 MB | **27 MB** | 55% less |

<sub>Time and memory: median of 10 launches after the first one, measured from outside the app until the home screen is visible. The numbers will differ on other computers. Signing time depends on the card, the timestamp or GAUDI, and is not included.</sub>

## Signature stamps

Each design takes its shape from something in the signature. The text of the stamp can be selected in the PDF.

<table>
  <tr>
    <td width="50%"><img src="docs/img/aviso-roseta.webp" alt="Roseta stamp in standard, strip and square formats"><br><b>Rosette</b><br>Generated from the name and ID number. It is the same on all of a person's signatures.</td>
    <td width="50%"><img src="docs/img/aviso-mosaico.webp" alt="Mosaico stamp in standard, strip and square formats"><br><b>Mosaic</b><br>Generated from the SHA-256 hash of the PDF before signing.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/aviso-dial.webp" alt="Dial stamp in standard, strip and square formats"><br><b>Dial</b><br>Shows the time on a 24-hour clock.</td>
    <td width="50%"><img src="docs/img/aviso-trazo.webp" alt="Trazo stamp in standard, strip and square formats"><br><b>Stroke</b><br>Generated from the letters of the name. No background.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/aviso-mandelbrot.webp" alt="Mandelbrot stamp in standard, strip and square formats"><br><b>Mandelbrot</b><br>Generated from the hash of the PDF, which picks a corner of the set, the zoom and the colors.</td>
    <td width="50%"><img src="docs/img/aviso-julia.webp" alt="Julia stamp in standard, strip and square formats"><br><b>Julia</b><br>Generated from the name and ID number. It is the same on all of a person's signatures. No background.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/aviso-helecho.webp" alt="Helecho stamp in standard, strip and square formats"><br><b>Fern</b><br>A fractal frond generated from the name and ID number. No background.</td>
    <td width="50%"><img src="docs/img/aviso-carreta.webp" alt="Carreta stamp in standard, strip and square formats"><br><b>Oxcart</b><br>A traditional Costa Rican oxcart wheel, painted according to the name and ID number.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/aviso-cielo.webp" alt="Cielo stamp in standard, strip and square formats"><br><b>Sky</b><br>The sky over San José at the moment of signing, even in daytime. With GAUDI it uses the time of the request.</td>
    <td width="50%"><img src="docs/img/aviso-pulso.webp" alt="Pulso stamp in standard, strip and square formats"><br><b>Pulse</b><br>One bar for each digit of the PDF's SHA-256 hash. The red ones are the eight digits written on the stamp.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/aviso-linea.webp" alt="Línea stamp in standard, strip and square formats"><br><b>Line</b><br>A discreet signature line that ripples according to the PDF's SHA-256 hash. No background.</td>
    <td width="50%"><img src="docs/img/aviso-sello.webp" alt="Sello stamp in standard, strip and square formats"><br><b>Seal</b><br>A fine seal with the initials. Its marks come from the name and ID number, and it is the same on all of a person's signatures. No background.</td>
  </tr>
</table>

### My signature

With **Add my signature**, below the designs, you can use an image of your handwritten signature: a PNG with a transparent background or a JPG with a white one, at least 800 × 200 px. The preview shows all three formats. In the standard one you choose whether the signature goes on top or on the left, and in all of them you can adjust its size and position within its space.

eSign always writes the name, the ID number and the date: with a card they come from the certificate, and with GAUDI, from the signature details. The image never covers them. eSign saves the image again without metadata, removes its background, and keeps it only on your computer, in the eSign data folder.

The formats are **standard**, **strip** and **square**. When you resize the stamp from its corner, eSign picks the one that fits best. The reason for signing only appears in the standard format, when signing with a card.

| Action | Keyboard |
| --- | --- |
| Open a PDF | <kbd>Ctrl</kbd> + <kbd>O</kbd> |
| Move the selected stamp | <kbd>←</kbd> <kbd>↑</kbd> <kbd>→</kbd> <kbd>↓</kbd> |
| Resize it | <kbd>Shift</kbd> + arrows |

**Export a sample** saves an unsigned copy with the stamp marked «Vista previa» (preview), so you can check how it looks.

Since eSign 1.0.2, a personal stamp add-on appears under **Choose your stamp** if its `aviso-personal.json` file is in `%LOCALAPPDATA%\eSign`. eSign updates keep that file.

### The stamp in several places

If you are asked for a visible signature on more than one page, select the stamp, click **Repeat the stamp** and choose the page for the other one. Each stamp is moved and resized on its own, and **Remove this one** takes away any you don't need. It works with a card and with GAUDI.

There is still **only one signature**, and it protects the whole document: you enter the PIN once and the validator shows one signature. The first stamp is the signature field itself, and the others are drawn on the pages before signing. That is why the stamp can't be repeated on a PDF that already has a signature: the earlier one would show up as altered.

## Installation

1. **Install the official software** for the way you plan to sign:

   | To sign with | You need |
   | --- | --- |
   | 💳 Card | A reader and the drivers from [Soporte Firma Digital](https://edigital.soportefirmadigital.com/sfdj/index?lang=es). The site asks for your card's serial number. |
   | 📱 GAUDI | The GAUDI Agent, available from the [Central Bank's website](https://www.bccr.fi.cr/cr/es/firma-digital/certificados-de-personas-fisicas.html). |

2. **Download and open [`Instalar-eSign.exe`](https://github.com/reiterstahl/esign/releases/latest/download/Instalar-eSign.exe).** It includes everything else and adds eSign to your account's Start menu.

If the installer finds neither a compatible driver nor the GAUDI Agent, it offers to open the official website. Once you have installed what is missing, run it again.

The installer also adds **Sign with eSign** to the right-click menu of PDFs in File Explorer, and eSign to **Open with**. On Windows 11 the entry is under **Show more options**. It doesn't change the program that opens your PDFs. Uninstalling eSign removes both.

In **About eSign**, eSign checks for a new version. **Download and install** fetches it, and **Restart to install** closes eSign, updates it and opens it again. If you turn off **Install updates automatically**, eSign downloads nothing on its own but still tells you in that dialog.

### If Microsoft Defender flags eSign

Microsoft Defender flagged eSign 1.3.1 as `Trojan:Win32/Bearfoos.A!ml` on some computers, and a test build of 2.2.0 as `Trojan:Win32/Wacatac.B!ml`. **These are false positives.** The `!ml` means that an automatic model flagged the file, not that malicious code was found. It happens to many free programs without code signing, and every new version reaches Microsoft with no history.

- The blocked files were exactly the ones GitHub Actions builds from the code in this repository, which you can review in full.
- They were reported to Microsoft as false positives.
- Since **2.0.0**, eSign for Windows is a native program written in Rust and no longer uses PyInstaller, the packager shared by many programs that get flagged by mistake.
- Since **2.2.0**, the installer and `eSign.exe` carry all their details: what they are, who makes them and which version they are. You can see them in **Properties › Details**.

If it happens to you:

1. Download eSign only from this repository's [releases page](https://github.com/reiterstahl/esign/releases).
2. In **Windows Security › Virus & threat protection › Protection history**, open the eSign alert and choose **Restore** or **Allow on device**.
3. If your version was quarantined, run [`Instalar-eSign.exe`](https://github.com/reiterstahl/esign/releases/latest/download/Instalar-eSign.exe) again. Your details, your stamp and your signature image are kept.
4. If you want to help, report it as a false positive on [Microsoft's portal](https://www.microsoft.com/en-us/wdsi/filesubmission) too, with the detection name. The more reports, the sooner it gets fixed.

If Defender flags a new version, open an [issue](https://github.com/reiterstahl/esign/issues) with the detection name.

### On Mac

eSign for Mac needs a Mac with an Apple chip (M1 or later) and macOS 15 or later. For now it signs PDFs; Office documents can only be signed on Windows.

1. **Install the official software**: the **Usuarios MAC** installer from [Soporte Firma Digital](https://edigital.soportefirmadigital.com/sfdj/index?lang=es). It includes the card driver and the GAUDI Agent.
2. **Download [`eSign-macOS.dmg`](https://github.com/reiterstahl/esign/releases/latest/download/eSign-macOS.dmg)**, open it and drag eSign to **Applications**.
3. **The first time**, macOS won't open it because eSign is not notarized by Apple. Open eSign and close the warning. Then, in **System Settings › Privacy & Security**, click **Open Anyway** and confirm. You only do this once.

With GAUDI, the Mac Agent doesn't accept files from other apps. eSign prepares a copy with the stamp and shows it in Finder; in the Agent you choose **Firmar** (Sign), drag that copy in, approve on your phone and save it in the same folder. eSign checks it and leaves the signed copy next to the original.

On Mac, eSign doesn't update itself: **About eSign** tells you when there is a new version and opens the download page.

## Signing several PDFs

Select several files when opening, or use **Add PDFs**. In File Explorer you can also select several PDFs and choose **Sign with eSign**: if eSign is already open, they are added to that window. Select each document in the list, place its stamp on the page you want and click **Save position**. When they are all ready, choose card or GAUDI and click **Sign all**.

With a card you enter the PIN once. With GAUDI, connect when you select that method. Approve each PDF on your phone, close the Agent's success message and choose **Send the next PDF**. Each signed copy is saved next to its original PDF.

When you finish, **Back** keeps the PDFs and their positions. If the batch was interrupted, you can resume the pending ones or switch methods to sign them all again. **New** opens an empty session and **Quit** closes eSign.

## Signing Office documents

1. Click **Office** in the eSign toolbar and choose a Word (`.docx`), Excel (`.xlsx`) or PowerPoint (`.pptx`) file.
2. Check the name and ID number on the certificate. With the card connected, complete the signature in the GAUDI Agent for Windows. To approve it from your phone, remove the card before clicking **Send copy to GAUDI**.
3. eSign checks the native signature, the identity on the certificate and the document's content. If GAUDI saved the result somewhere else, use **Choose signed copy**. The `-firmado` result is left next to the original.

All three formats require the **GAUDI Agent**. You can see the invisible signature under **File → Info → View Signatures** in desktop Office. [Microsoft's guide to viewing signatures](https://support.microsoft.com/en-us/office/security-privacy/view-digital-signature-and-certificate-details).

## How it signs

### 💳 With a card

<table>
  <tr>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/tarjeta-1-oscuro.webp"><img src="docs/img/tarjeta-1-claro.webp" width="270" alt="Step 1: check the certificate details and enter the PIN"></picture><br><b>1.</b> Enter your PIN</td>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/tarjeta-2-oscuro.webp"><img src="docs/img/tarjeta-2-claro.webp" width="270" alt="Step 2: eSign signs and requests the timestamp"></picture><br><b>2.</b> eSign signs and requests the timestamp</td>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/tarjeta-3-oscuro.webp"><img src="docs/img/tarjeta-3-claro.webp" width="270" alt="Step 3: the signed copy is ready"></picture><br><b>3.</b> Open or validate the copy</td>
  </tr>
</table>

```mermaid
sequenceDiagram
    actor P as Person
    participant E as eSign
    participant T as Card
    participant C as Certificate services
    participant S as SINPE TSA

    P->>E: Places the stamp and enters the PIN
    E->>C: Checks the chain and revocation
    C-->>E: Validation data
    E->>T: Asks it to sign the document hash
    T-->>E: Signature (the key never leaves the card)
    E->>S: Requests the signature timestamp
    S-->>E: Timestamp
    E->>E: Saves the validation data in the PDF
    E->>S: Requests the timestamp for the whole document
    S-->>E: Archive timestamp
    E-->>P: contrato-firmado.pdf
```

### 📱 With GAUDI

<table>
  <tr>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/gaudi-1-oscuro.webp"><img src="docs/img/gaudi-1-claro.webp" width="270" alt="Step 1: confirm the name and ID number on the certificate"></picture><br><b>1.</b> Confirm your details</td>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/gaudi-2-oscuro.webp"><img src="docs/img/gaudi-2-claro.webp" width="270" alt="Step 2: approve the signature on your phone"></picture><br><b>2.</b> Approve on your phone</td>
    <td align="center" valign="top" width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/gaudi-3-oscuro.webp"><img src="docs/img/gaudi-3-claro.webp" width="270" alt="Step 3: eSign checked the signed copy and shows the official time"></picture><br><b>3.</b> eSign checks the copy</td>
  </tr>
</table>

```mermaid
sequenceDiagram
    actor P as Person
    participant E as eSign
    participant G as GAUDI Agent
    participant M as Phone

    P->>E: Places the stamp and confirms their details
    E->>E: Prepares a copy with the stamp
    E->>G: Opens the signing action
    G->>M: Sends the request
    P->>M: Approves
    M-->>G: Approval
    G-->>E: Signed PDF in the request folder
    E->>E: Checks signature, identity, timestamp and stamp
    E-->>P: contrato-firmado-gaudi.pdf
```

- **Connect in the GAUDI Agent** when you choose this method. Remove your card so that GAUDI asks for approval on your phone.
- **If GAUDI doesn't open**, eSign shows you the exact path of the copy so you can choose it from the Agent.
- **If GAUDI saved the copy somewhere else**, use **Choose the signed file**.
- **If the request expired**, close it in the Agent and choose **Reconnect and resend**. eSign checks whether a signed copy has already arrived before sending again.
- **To see the certificate in Acrobat**, click the stamp to open the signature panel. Select the signature and open the certificate details.
- **The time on the stamp is the time of the request.** The official time is kept in the PDF's timestamp and shown when you finish.
- **On a PDF that already has a signature**, yours goes without a visible stamp, because drawing one would alter the earlier signature. eSign gives GAUDI the PDF untouched, and your signature appears in the signature panel. If you want it to show on the page, sign with your card.

<details>
<summary><b>Acrobat compatibility</b></summary>
<br>

This option appears for PDFs with accessibility tags and is on by default. It rewrites the copy without those tags before GAUDI signs it, because Acrobat may report the timestamp as a later change. Uncheck it if you need to keep the tags in that document.

</details>

## Security and privacy

| What | How eSign handles it |
| --- | --- |
| **PIN** | Used to open the session with the card. It is never saved and never appears in error messages. |
| **Document** | When you sign a PDF directly with a card, eSign requests timestamps using hashes and checks the certificate's status. For Office, and for signing PDFs from your phone, a copy is handed to the GAUDI Agent. |
| **Trust** | The certificate chain must lead to the [national SHA-2 root](https://www.bccr.fi.cr/cr/es/firma-digital/informacion-general/certificados-de-la-autoridad-certificadora-ca.html), included in the app, and revocation is always checked. |
| **Output file** | It is either written in full or not at all. An error halfway through never leaves an incomplete PDF. |
| **My signature** | The image is kept only on your computer, without metadata. eSign always writes the name, ID number and date on the stamp. |

### Privacy policy

eSign has no accounts, ads or analytics, and no server of its own: **the people who make eSign never receive your documents or your data.** This applies to every edition: the installer, the portable one, the Mac one and the Microsoft Store one.

**What it stores.** Only on your computer: the name and ID number from the last signature verified with GAUDI, the list of your latest signed documents, your signature image if you added one, and your preferences. The details are in [What eSign stores on your computer](#stores). You can clear the list or turn it off from the home screen, and remove the rest by deleting the data folder. In the Microsoft Store edition, Windows deletes everything when you uninstall it.

**What it connects to, and why:**

| Service | When | What it receives |
| --- | --- | --- |
| The ones named in your certificate, run by the Central Bank of Costa Rica | When signing with a card and when checking a signature | The serial number of the certificate being checked. They don't receive the document. |
| SINPE timestamping | When signing a PDF with a card | A SHA-256 hash, from which the document can't be recovered. |
| The GAUDI Agent, installed on your computer | When signing from your phone or signing an Office document | A copy of the document. What it does with it is up to that program, which belongs to the Central Bank. |
| GitHub | When checking for new versions, in the installer and Mac editions | What any site you visit receives, such as your IP address. The Microsoft Store edition doesn't use it. |

If you have a question or find a problem, open an [issue](https://github.com/reiterstahl/esign/issues), without attaching documents or personal data.

### How it checks what GAUDI returns

Before accepting a copy from GAUDI, eSign checks that:

- [x] it starts with the same bytes as the PDF it prepared;
- [x] the signature is intact, valid and trusted;
- [x] the name and ID number on the certificate match those on the stamp;
- [x] it has a verifiable timestamp;
- [x] the page with the stamp looks exactly the same as before signing.

If Microsoft Defender flags eSign as a threat, read [what to do about that false positive](#if-microsoft-defender-flags-esign).

For an independent check, use the [Central Bank's validator](https://www.centraldirecto.fi.cr/Sitio/FVA_ValidarDocumentoPublico/ValidarDocumentoPublico). The final screen has a button that opens it.

<details>
<summary><b id="stores">What eSign stores on your computer</b></summary>
<br>

The data stays in your account: `%LOCALAPPDATA%\eSign` on Windows and `~/Library/Application Support/eSign` on Mac. The Microsoft Store edition uses its package's `LocalState` folder, under `%LOCALAPPDATA%\Packages`.

| File | Contents |
| --- | --- |
| `identidad.json` | Name and ID number from the last signature verified with GAUDI |
| `preferencias.json` | Stamp design, theme, language and signing method |
| `recientes.json` | The last 30 signed documents shown on the home screen: path, date and method. You can clear it or turn it off from that screen. |
| `mi-firma.png`, `mi-firma.json` | Your signature image and its position on the stamp, if you loaded one |
| `avisos.json` | Whether you have already seen the explanation about the local network permission (Mac) |
| `instancia.lock`, `actualizacion.lock` | Prevent eSign from opening twice or updating twice at the same time |
| `GAUDI\` | Working copies that eSign deletes when the signature is complete. When the installed app opens, eSign deletes copies older than 24 hours whose name and content match the hash saved in `.esign`. It keeps modified responses and copies from earlier versions without that mark. On Mac they are in `~/eSign/GAUDI`, a folder the GAUDI Agent can see. |
| `actualizaciones.json` | Automatic update preference (Windows) |
| `actualizacion-verificada.json` | The signed manifest of the downloaded version, checked again before installing it (Windows) |
| `actualizaciones.log` | Errors when downloading updates (Windows) |

</details>

## For reading PDFs: Pidi

[**Pidi**](https://pidi.centeran.com/) is a simple, lightweight PDF reader for Windows by the same author. It is also free software, and its interface is available in English.

| If you want to… | Use |
|---|---|
| Read, search, copy from or print a PDF | **Pidi** |
| See who signed a PDF and whether it changed after signing | **Pidi** |
| Sign a PDF now and then, while reading it | **Pidi**, with its optional signing add-on, which uses eSign's engine |
| Sign several PDFs at once, repeat the stamp in several places, or sign Office documents | **eSign** |
| Sign on a Mac | **eSign** |

They are independent programs: neither one needs or installs the other. [Pidi website](https://pidi.centeran.com/) · [Code on GitHub](https://github.com/reiterstahl/pidi)

## Development

### Architecture

eSign is a native Rust program, in [`rust/`](rust), and it is the same for Windows and Mac. The window uses Slint, and PDFium draws the pages.

The previous version, in Python, is still in the repository as a referee for the tests: the stamps from both are compared, and pyHanko validates every signature.

```mermaid
flowchart TB
    subgraph W["Windows and Mac · Rust"]
        ventana["rust/ventana<br>interface and operations"]
        motor["rust/src<br>stamps, PAdES, GAUDI and Office"]
    end

    subgraph EXT["Costa Rica's digital signature"]
        tarjeta["Card · PKCS#11"]
        tsa["SINPE TSA"]
        gaudi["GAUDI Agent"]
    end

    ventana --> motor
    motor --> tarjeta & tsa & gaudi
```

| Path | Contents |
| --- | --- |
| [`rust/src/`](rust/src) | The engine: vector stamps, card, timestamps, GAUDI and Office |
| [`rust/ventana/`](rust/ventana) | The Windows and Mac app, its interface and updates |
| [`rust/pruebas/`](rust/pruebas) | Engine and window tests, with independent referees |
| [`firma_app.py`](firma_app.py) | Window of the Python version, no longer released and used for comparison in the tests |
| [`firmar_pdf.py`](firmar_pdf.py), [`firma_visible.py`](firma_visible.py) | Card signing, timestamps and command-line use |
| [`firma_movil.py`](firma_movil.py), [`gaudi_etiquetas.py`](gaudi_etiquetas.py) | Preparing the copy for GAUDI and checking the response |
| [`firma_office.py`](firma_office.py) | Native signatures in Word, Excel and PowerPoint |
| [`aviso_dibujo.py`](aviso_dibujo.py) and the other `aviso_*.py` files | Stamp designs, geometry and placement |
| [`firma_propia.py`](firma_propia.py) | Cleaning, validating and saving the handwritten signature image |
| [`plataforma.py`](plataforma.py), [`inicio_macos.py`](inicio_macos.py) | Mac-specific code in the Python version |
| [`datos/`](datos), [`web/`](web) | Stars for the Cielo stamp, logos, fonts and the interface of the Python version |
| [`windows/`](windows) | Windows packaging, installer and update test |
| [`tienda/`](tienda) | The package and listing for the [Microsoft Store](docs/tienda.md) (in Spanish) |
| [`macos/`](macos) | `.dmg` packaging, its test and the Mac diagnostics |

### Running from source

On Windows you need [Rust](https://rustup.rs) and the Visual Studio C++ build tools. The window looks for `pdfium.dll` next to the executable; `empaquetar.ps1` downloads it and leaves everything ready in `dist\eSign`:

```powershell
git clone https://github.com/reiterstahl/esign.git
cd esign
.\windows\empaquetar.ps1
.\dist\eSign\eSign.exe .\documento.pdf
```

[`rust/README.md`](rust/README.md) (in Spanish) explains how to build it from Linux and run its tests.

On Mac you need an Apple chip, [Rust](https://rustup.rs), the Xcode command line tools, and Python 3 with pip, which only downloads PDFium and collects the licenses:

```bash
bash macos/empaquetar.sh
open dist/eSign.app
```

<details>
<summary><b>Signing from the command line</b></summary>
<br>

`firmar_pdf.py` signs with a card without opening the window and without a visible stamp. Python must have the same architecture as the driver. The first command shows the labels that the second one uses, and the PIN is requested in the terminal.

```powershell
$modulo = 'C:\Program Files\Smart Card Middleware\bin\idoPKCS.dll'
.\.venv\Scripts\python.exe .\firmar_pdf.py tarjetas --modulo $modulo

.\.venv\Scripts\python.exe .\firmar_pdf.py firmar .\documento.pdf .\documento-firmado.pdf `
  --modulo $modulo --token 'Card label' --certificado 'Signing certificate label' `
  --raiz .\certificados\raiz-nacional-cr.pem --razon 'I have reviewed this document'
```

Choose the card's **signing** certificate. If the key has a different label, set it with `--clave`. To add intermediate certificates, use `--cadena` once per file.

</details>

<details>
<summary><b>Building the packages</b></summary>
<br>

With Rust, Python 3.11 and the .NET SDK. Python only downloads PDFium and collects the licenses:

```powershell
.\windows\empaquetar.ps1
.\windows\empaquetar-instalador.ps1
```

The first command creates `dist\eSign-Windows.zip`, the portable version. The second leaves the installer and the update channel files in `dist\velopack`.

On Mac:

```bash
bash macos/empaquetar.sh
```

It creates `dist/eSign.app` with a local signature, and `dist/eSign-macOS.dmg`.

</details>

<details>
<summary><b>Changing a dependency</b></summary>
<br>

Versions are chosen in `requirements.in` (and PyInstaller in `requirements-empaquetar.in`). `requirements.txt` and `requirements-empaquetar.txt` are lockfiles with every dependency, for Windows and Mac, and the hash of each file: pip rejects any package that doesn't match. After changing a version, regenerate them with [uv](https://docs.astral.sh/uv/) using the command at the top of each one, in that order. The tests warn you if they are out of date.

</details>

### Publishing a version

```mermaid
flowchart LR
    v["Change VERSION and<br>rust/ventana/Cargo.toml"] --> p["Push to main"]
    p --> ci["GitHub Actions<br>packages and tests"]
    ci --> r["GitHub Release"]
    r --> d["eSign downloads it<br>in the background"]
    d --> a["Applied the next time<br>it opens"]
```

On every push to `main`, GitHub Actions builds the portable ZIP and the installer, and tests on a clean Windows the update from 1.3.8 and between two new versions. Then a separate job signs the manifest, and another checks that signature with the packaged app.

Publishing is manual. Wait for **verificar** to finish and attach these files from the same build to a release:

- `Instalar-eSign.exe`
- `releases.win.json`, `releases.win.json.sigstore.json` and the `*.nupkg` package, all three from the **Actualizaciones-eSign** artifact. **Canal-sin-firmar** is an intermediate step and is not published
- `eSign-macOS.dmg`, from the **eSign para macOS** workflow of the same commit

The updater accepts the manifest signed by the Windows workflow on `main` and checks the package's SHA-256 before applying it. Create the release as a draft, attach all the files, and publish it last. The repository's **Enable release immutability** option protects new versions once they are published.

The portable ZIP is optional and doesn't update itself. On Mac, **About eSign** only announces a published version (not a draft or a pre-release) that includes `eSign-macOS.dmg`.

## License

Copyright © 2026 Rolando QR

eSign is free software. You can use it, study it, modify it and share it under the [GNU General Public License, version 3](LICENSE) (`GPL-3.0-only`). If you distribute eSign or a modified version, you must do so under this same license and offer the source code. It comes with no warranty of any kind.

The fonts in [`web/fuentes`](web/fuentes) keep their own license, the SIL Open Font License. The constellation lines in [`datos/cielo.json`](datos/cielo.json) come from [d3-celestial](https://github.com/ofrohn/d3-celestial) and keep their [BSD license](datos/LICENCIA-d3-celestial.txt). The stars come from the Yale Bright Star Catalogue.

---

<div align="center">
The screenshots use a fictional person and document.
</div>

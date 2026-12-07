# Prueba en Mac: fase 0

Gracias por ayudar a llevar eSign a macOS. Esta prueba no instala eSign: solo revisa qué dejó en tu Mac el software oficial de firma digital y cómo funciona el Agente GAUDI. Toma unos 20 minutos.

## Qué necesitás

- Un Mac con chip Apple (M1 o posterior) y macOS 15 o superior. Para ver el chip y la versión, abrí  › **Acerca de esta Mac**.
- El instalador **Usuarios MAC** de [Soporte Firma Digital](https://edigital.soportefirmadigital.com/sfdj/index?lang=es), instalado. Reiniciá el Mac después de instalarlo.
- El Agente GAUDI, instalado y configurado con tu firma.
- Tu tarjeta, el lector y el teléfono con GAUDI.
- Un PDF de prueba que no tenga datos personales.

## 1. Diagnóstico

1. Abrí la aplicación **Terminal**, que está en Aplicaciones › Utilidades.
2. Copiá y pegá estas dos líneas, y pulsá <kbd>Retorno</kbd>:

   ```bash
   curl -fsSLO https://raw.githubusercontent.com/reiterstahl/esign/main/macos/diagnostico.sh
   bash diagnostico.sh
   ```

3. Cuando termine, aparece `eSign-diagnostico.txt` en tu Escritorio.

El script solo lee información: no instala nada, no cambia la configuración y no usa tu tarjeta. Antes de ejecutarlo podés leerlo con `cat diagnostico.sh`. En el informe, tu carpeta personal aparece como `~` y el nombre de tu cuenta, como `<cuenta>`. Revisá el informe antes de enviarlo y borrá lo que no quieras compartir.

## 2. Prueba del Agente GAUDI

Con la tarjeta fuera del lector, respondé estas preguntas. Si podés, tomá una captura de cada paso con <kbd>⌘</kbd> + <kbd>Mayús</kbd> + <kbd>4</kbd>.

1. **Al abrir el agente.** ¿Mostró macOS algún aviso, por ejemplo que es una aplicación para Intel o que necesita Rosetta? ¿Aparece un ícono en la barra de menús, arriba a la derecha?
2. **Desde el Finder.** Hacé clic derecho sobre el PDF de prueba. ¿Aparece GAUDI en **Abrir con**, en **Acciones rápidas** o en **Servicios**? ¿Con qué nombre?
3. **Desde el agente.** ¿Tiene una opción para elegir un archivo y firmarlo? ¿Cómo se llama?
4. **Al firmar.** Firmá el PDF de prueba y aprobá en el teléfono. ¿Dónde quedó la copia firmada y con qué nombre? ¿Se reemplazó el original o se creó un archivo nuevo?
5. **Office, si tenés tiempo.** Repetí la prueba con un documento de Word (`.docx`) sin datos personales. ¿El agente lo acepta?

## 3. Qué enviar

Enviale a Rolo, por un medio privado y no por GitHub:

- el informe `eSign-diagnostico.txt`, ya revisado;
- tus respuestas y las capturas, sin cédulas, nombres ni otros datos personales.

**No envíes el PDF firmado.** Contiene tu certificado de firma digital, con tu nombre y tu identificación.

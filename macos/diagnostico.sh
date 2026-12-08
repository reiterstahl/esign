#!/bin/bash
# Diagnóstico de eSign para macOS. Solo lee: no instala, no cambia nada y no abre la tarjeta.
# Uso: bash diagnostico.sh (fase 6 del plan de macOS, solo si la prueba final falla)
# El informe queda en el Escritorio. Revisalo antes de enviarlo.

set -u
SALIDA="$HOME/Desktop/eSign-diagnostico.txt"
CUENTA=$(id -un)

limpiar() {
    # Reemplaza la carpeta personal y el nombre de la cuenta en todo el informe.
    sed -e "s#$HOME#~#g" -e "s#/Users/$CUENTA#~#g" -e "s#$CUENTA#<cuenta>#g"
}

titulo() { printf '\n## %s\n\n' "$1"; }

arquitectura() {
    # Muestra las arquitecturas de un binario, por ejemplo «arm64 x86_64».
    if [ -f "$1" ]; then
        printf '%s: %s\n' "$1" "$(lipo -archs "$1" 2>/dev/null || file -b "$1")"
    fi
}

clave_plist() {
    # Imprime una clave de un Info.plist, si existe.
    local valor
    valor=$(plutil -extract "$2" json -o - "$1" 2>/dev/null) && printf '%s: %s\n' "$2" "$valor"
}

describir_app() {
    local app="$1" plist="$1/Contents/Info.plist" ejecutable
    printf '### %s\n\n' "$app"
    [ -f "$plist" ] || { echo "Sin Info.plist"; return; }
    for clave in CFBundleIdentifier CFBundleName CFBundleShortVersionString CFBundleVersion LSMinimumSystemVersion \
        CFBundleExecutable CFBundleDocumentTypes CFBundleURLTypes NSServices UTExportedTypeDeclarations \
        LSUIElement JVMOptions JavaX; do
        clave_plist "$plist" "$clave"
    done
    ejecutable=$(plutil -extract CFBundleExecutable raw -o - "$plist" 2>/dev/null)
    [ -n "$ejecutable" ] && arquitectura "$app/Contents/MacOS/$ejecutable"
    echo
    echo "Firma del paquete:"
    codesign -dv "$app" 2>&1 | grep -E '^(Identifier|Format|Authority|TeamIdentifier|Runtime)' || true
    echo
    echo "Contenido de Contents (dos niveles):"
    find "$app/Contents" -maxdepth 2 2>/dev/null | sed "s#^$app/##" | sort | head -60
    echo
    echo "Bibliotecas, extensiones y Java incluidos:"
    find "$app" \( -name '*.dylib' -o -name '*.appex' -o -name '*.jar' -o -name 'java' -o -name '*.workflow' \) \
        2>/dev/null | sed "s#^$app/##" | head -40
    echo
}

{
    echo "# Diagnóstico de eSign para macOS"
    echo
    echo "Fecha: $(date '+%Y-%m-%d %H:%M %Z')"

    titulo "Sistema"
    sw_vers
    echo "Chip: $(sysctl -n machdep.cpu.brand_string 2>/dev/null) ($(uname -m))"
    echo "Rosetta instalado: $([ -f /Library/Apple/usr/libexec/oah/libRosettaRuntime ] && echo sí || echo no)"

    titulo "eSign"
    instalada=no
    for app in /Applications/eSign.app "$HOME/Applications/eSign.app"; do
        [ -d "$app" ] || continue
        instalada=sí
        printf '### %s\n\n' "$app"
        clave_plist "$app/Contents/Info.plist" CFBundleShortVersionString
        clave_plist "$app/Contents/Info.plist" LSMinimumSystemVersion
        arquitectura "$app/Contents/MacOS/eSign"
        echo "Firma local: $(codesign --verify --deep --strict "$app" 2>&1 && echo válida)"
        if xattr -p com.apple.quarantine "$app" >/dev/null 2>&1; then echo "Cuarentena: sí"; else echo "Cuarentena: no"; fi
        echo "Gatekeeper: $(spctl --assess --type execute "$app" 2>&1 | head -1)"
        echo
    done
    [ "$instalada" = no ] && echo "eSign no está en Aplicaciones."
    datos="$HOME/Library/Application Support/eSign"
    if [ -d "$datos" ]; then
        echo "Archivos de configuración: $(find "$datos" -maxdepth 1 -type f -exec basename {} \; | sort | tr '\n' ' ')"
    fi
    # Solo la cantidad: los nombres de las copias son los de los documentos.
    [ -d "$HOME/eSign/GAUDI" ] && echo "Copias para GAUDI pendientes: $(find "$HOME/eSign/GAUDI" -mindepth 1 -maxdepth 1 | wc -l | tr -d ' ')"

    titulo "Paquetes de firma digital instalados"
    pkgutil --pkgs | grep -iE 'firma|gaudi|bccr|athena|idemia|oberthur|scm|idprime|safenet|gemalto|thales|cert' || echo "Ninguno encontrado"

    titulo "Bibliotecas PKCS#11 conocidas"
    for ruta in \
        "/Library/Application Support/Athena/libASEP11.dylib" \
        "/Library/SCMiddleware/libidop11.dylib" \
        "/usr/local/lib/libASEP11.dylib" \
        "/usr/local/lib/libidop11.dylib" \
        "/usr/local/lib/libIDPrimePKCS11.dylib" \
        "/Library/Frameworks/eToken.framework/Versions/Current/libeToken.dylib"; do
        if [ -e "$ruta" ]; then
            arquitectura "$ruta"
            [ -L "$ruta" ] && echo "  enlace hacia: $(readlink "$ruta")"
        fi
    done

    titulo "Otras bibliotecas que parecen PKCS#11"
    find /Library /usr/local/lib /opt/homebrew/lib -maxdepth 4 -iname '*.dylib' 2>/dev/null \
        | grep -iE 'p11|pkcs|asep|idop|idprime|etoken' | while read -r ruta; do arquitectura "$ruta"; done

    titulo "Archivos instalados por los paquetes de firma digital"
    for paquete in $(pkgutil --pkgs | grep -iE 'firma|gaudi|bccr|athena|idemia|oberthur|scm|idprime'); do
        echo "### $paquete"
        pkgutil --pkg-info "$paquete" | grep -E 'version|volume|location'
        pkgutil --files "$paquete" | grep -iE '\.dylib$|\.app$|\.bundle$|\.plist$|\.appex$|\.token$' | head -40
        echo
    done

    titulo "Lectores y controladores de tarjeta"
    # Solo las secciones de lectores y controladores. Las de tarjetas y certificados se omiten.
    system_profiler SPSmartCardsDataType 2>/dev/null | awk '
        /^[^ ].*:$/ { mostrar = ($0 ~ /Reader|Driver|Lector|Controlador/) }
        mostrar' | head -40
    echo
    echo "Extensiones CryptoTokenKit:"
    pluginkit -m -p com.apple.ctk-tokens 2>/dev/null || echo "Ninguna"

    titulo "Agente GAUDI y aplicaciones relacionadas"
    encontrada=no
    for app in /Applications/*.app /Applications/*/*.app "$HOME/Applications"/*.app; do
        case "$(basename "$app")" in
            *[Gg][Aa][Uu][Dd][Ii]*|*[Ff]irma*|*BCCR*|*[Aa]thena*|*IDEMIA*|*[Ii]dprime*)
                describir_app "$app"; encontrada=sí ;;
        esac
    done
    [ "$encontrada" = no ] && echo "No se encontró ninguna aplicación con esos nombres."

    titulo "Extensiones del Finder, servicios y agentes en segundo plano"
    pluginkit -m -A -v 2>/dev/null | grep -iE 'gaudi|firma|bccr' || echo "Sin extensiones relacionadas"
    relacionados=no
    for ruta in "$HOME/Library/Services"/* /Library/Services/* /Library/LaunchAgents/* /Library/LaunchDaemons/* \
        "$HOME/Library/LaunchAgents"/*; do
        case "$ruta" in
            *[Gg][Aa][Uu][Dd][Ii]*|*[Ff]irma*|*[Bb][Cc][Cc][Rr]*|*[Aa]thena*|*[Ii][Dd][Ee][Mm][Ii][Aa]*)
                echo "$ruta"; relacionados=sí ;;
        esac
    done
    [ "$relacionados" = no ] && echo "Sin servicios ni agentes relacionados"
    echo
    echo "Procesos en ejecución:"
    pgrep -il 'gaudi|firma|bccr' | awk '{print $2}' | sort -u || true

    titulo "Python"
    for python in /usr/bin/python3 /opt/homebrew/bin/python3.11 /usr/local/bin/python3.11 \
        /Library/Frameworks/Python.framework/Versions/3.11/bin/python3.11; do
        [ -x "$python" ] && echo "$python" && arquitectura "$python"
    done
    xcode-select -p >/dev/null 2>&1 && echo "Herramientas de línea de comandos: sí" || echo "Herramientas de línea de comandos: no"
} 2>&1 | limpiar > "$SALIDA"

echo "Listo. El informe está en el Escritorio: eSign-diagnostico.txt"
echo "Revisalo antes de enviarlo. No incluye la tarjeta, certificados ni datos de la cuenta."

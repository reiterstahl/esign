//! Entradas del Explorador de Windows: «Firmar con eSign» en los PDF y eSign en «Abrir con». Se registran solo para el
//! usuario, sin permisos de administrador, y no cambian el programa predeterminado. Son las mismas que las de la versión en
//! Python: al reemplazarla quedan apuntando a este programa.
#![cfg(windows)]

use crate::idioma::t;
use std::path::Path;
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows_registry::{CURRENT_USER, Result, Type};

const CLASES: &str = r"Software\Classes";
const VERBO: &str = r"SystemFileAssociations\.pdf\shell\eSign.Firmar";
const PROGID: &str = "eSign.PDF";
const APLICACION: &str = r"Applications\eSign.exe";
const ABRIR_CON: &str = r".pdf\OpenWithProgids";

fn valores(ejecutable: &Path) -> Vec<(String, &'static str, String)> {
    let programa = ejecutable.display();
    let comando = format!("\"{programa}\" \"%1\"");
    let v = |ruta: &str, nombre, valor: &str| (ruta.to_string(), nombre, valor.to_string());
    vec![
        v(VERBO, "", &t("Firmar con eSign")),
        v(VERBO, "Icon", &format!("\"{programa}\",0")),
        // Con «Player», Windows muestra la opción hasta con 100 PDF elegidos; con «Document» el tope es 15.
        v(VERBO, "MultiSelectModel", "Player"),
        v(&format!(r"{VERBO}\command"), "", &comando),
        v(PROGID, "", &t("Documento PDF")),
        v(&format!(r"{PROGID}\shell\open\command"), "", &comando),
        v(APLICACION, "FriendlyAppName", "eSign"),
        v(&format!(r"{APLICACION}\SupportedTypes"), ".pdf", ""),
        v(&format!(r"{APLICACION}\shell\open\command"), "", &comando),
    ]
}

fn registrado(ejecutable: &Path, base: &str) -> bool {
    valores(ejecutable).iter().all(|(ruta, nombre, valor)| {
        CURRENT_USER.open(format!(r"{base}\{ruta}")).and_then(|c| c.get_string(nombre)).is_ok_and(|v| v == *valor)
    }) && CURRENT_USER.open(format!(r"{base}\{ABRIR_CON}")).and_then(|c| c.get_type(PROGID)).is_ok()
}

fn registrar(ejecutable: &Path, base: &str) -> Result<()> {
    for (ruta, nombre, valor) in valores(ejecutable) {
        CURRENT_USER.create(format!(r"{base}\{ruta}"))?.set_string(nombre, valor)?;
    }
    const SIN_TIPO: Type = Type::Other(0);
    // Valor vacío, pero con una dirección real: Windows rechaza la de `&[]`, que no apunta a memoria (ERROR_NOACCESS).
    static NADA: [u8; 1] = [0];
    CURRENT_USER.create(format!(r"{base}\{ABRIR_CON}"))?.set_bytes(PROGID, SIN_TIPO, &NADA[..0])?;
    avisar_al_explorador();
    Ok(())
}

fn quitar(base: &str) {
    for ruta in [VERBO, PROGID, APLICACION] {
        _ = CURRENT_USER.remove_tree(format!(r"{base}\{ruta}"));
    }
    // En esta clave hay entradas de otros programas: solo se quita la de eSign.
    if let Ok(clave) = CURRENT_USER.options().read().write().open(format!(r"{base}\{ABRIR_CON}")) {
        _ = clave.remove_value(PROGID);
    }
    avisar_al_explorador();
}

/// Registra las entradas si faltan o apuntan a otra ruta.
pub fn asegurar(ejecutable: &Path) -> Result<()> {
    if registrado(ejecutable, CLASES) { Ok(()) } else { registrar(ejecutable, CLASES) }
}

pub fn eliminar() {
    quitar(CLASES);
}

fn avisar_al_explorador() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let base = format!(r"Software\eSign-prueba-{}", std::process::id());
        let (uno, otro) = (Path::new(r"C:\Año 1\eSign\current\eSign.exe"), Path::new(r"D:\eSign.exe"));
        assert!(!registrado(uno, &base));
        registrar(uno, &base).unwrap();
        assert!(registrado(uno, &base) && !registrado(otro, &base));
        registrar(otro, &base).unwrap();
        assert!(registrado(otro, &base) && !registrado(uno, &base));
        let abrir_con = CURRENT_USER.create(format!(r"{base}\{ABRIR_CON}")).unwrap();
        abrir_con.set_string("Otro.PDF", "").unwrap();
        quitar(&base);
        assert!(CURRENT_USER.open(format!(r"{base}\{VERBO}")).is_err());
        assert!(abrir_con.get_type(PROGID).is_err() && abrir_con.get_type("Otro.PDF").is_ok(), "tocó lo de otro programa");
        CURRENT_USER.remove_tree(base).unwrap();
    }
}

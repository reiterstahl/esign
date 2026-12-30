//! Si eSign vino de la Microsoft Store. Ahí vive en un paquete: Windows lo actualiza, lo que anota en el registro es solo
//! suyo, y al desinstalarlo se borra todo lo que guardó.

use esign_motor::sistema;
use std::path::PathBuf;

/// La carpeta de eSign en la cuenta de la persona.
///
/// Dentro del paquete, Windows desvía lo que se escribe en AppData a un lugar que los demás programas no miran, así que el
/// Agente GAUDI no encontraría la copia para firmar. `LocalState` es la carpeta del paquete que sí se ve desde afuera.
pub fn carpeta_datos() -> PathBuf {
    propia().unwrap_or_else(sistema::carpeta_datos)
}

pub fn carpeta_gaudi() -> PathBuf {
    propia().map_or_else(sistema::carpeta_gaudi, |c| c.join("GAUDI"))
}

fn propia() -> Option<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(local.join("Packages").join(familia()?).join("LocalState"))
}

/// El nombre de familia del paquete. `None` con el instalador, la versión portátil y fuera de Windows.
#[cfg(windows)]
pub fn familia() -> Option<&'static str> {
    use std::sync::OnceLock;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::Storage::Packaging::Appx::{GetCurrentPackageFamilyName, PACKAGE_FAMILY_NAME_MAX_LENGTH};
    use windows::core::PWSTR;

    static FAMILIA: OnceLock<Option<String>> = OnceLock::new();
    let leer = || {
        // Uno más, para el cero del final.
        let mut nombre = [0; PACKAGE_FAMILY_NAME_MAX_LENGTH as usize + 1];
        let mut largo = nombre.len() as u32;
        let r = unsafe { GetCurrentPackageFamilyName(&mut largo, Some(PWSTR(nombre.as_mut_ptr()))) };
        let nombre = nombre.get(..(largo as usize).checked_sub(1)?)?;
        (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(nombre))
    };
    FAMILIA.get_or_init(leer).as_deref()
}

#[cfg(not(windows))]
pub fn familia() -> Option<&'static str> {
    None
}

#[test]
fn sin_paquete_todo_sigue_donde_estaba() {
    assert_eq!(familia(), None);
    assert_eq!(carpeta_datos(), sistema::carpeta_datos());
    assert_eq!(carpeta_gaudi(), sistema::carpeta_gaudi());
}

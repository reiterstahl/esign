//! «Firmar con eSign» en el menú del Explorador, para la edición de la Microsoft Store.
//!
//! El instalador lo registra con unas claves, pero lo que un paquete anota en el registro solo lo ve él: ahí Windows pide un
//! objeto COM, que carga en un proceso aparte del Explorador (`tienda/AppxManifest.xml`). Este dice el título, muestra el
//! icono y abre eSign con los PDF elegidos. No lee los documentos.
#![cfg(windows)]

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::process::Command;
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_NOTIMPL, E_POINTER, HINSTANCE, HMODULE, S_FALSE,
};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, LANG_SPANISH};
use windows::Win32::UI::Shell::{
    ECF_DEFAULT, ECS_ENABLED, IEnumExplorerCommand, IExplorerCommand, IExplorerCommand_Impl, IShellItemArray,
    SHStrDupW, SIGDN_FILESYSPATH,
};
use windows::core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, Interface, PWSTR, Ref, Result, implement};

/// El mismo que dice el manifiesto.
const CLASE: GUID = GUID::from_u128(0x6f1d3c52_8a0e_4b7b_9d64_2c5b7e90a1f3);
/// Una línea de órdenes tiene un largo máximo. Lo que no entra va en otra: eSign los junta en la misma ventana.
const JUNTOS: usize = 60;

static BIBLIOTECA: std::sync::atomic::AtomicPtr<c_void> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

#[implement(IExplorerCommand)]
struct Firmar;

impl IExplorerCommand_Impl for Firmar_Impl {
    fn GetTitle(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        // El idioma principal son los diez bits de abajo.
        let idioma = u32::from(unsafe { GetUserDefaultUILanguage() }) & 0x3ff;
        copiar(if idioma == LANG_SPANISH { "Firmar con eSign" } else { "Sign with eSign" })
    }

    fn GetIcon(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        copiar(&format!("{},0", programa()?.display()))
    }

    fn GetToolTip(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(CLASE)
    }

    fn GetState(&self, _: Ref<IShellItemArray>, _: BOOL) -> Result<u32> {
        Ok(ECS_ENABLED.0 as u32)
    }

    fn Invoke(&self, elegidos: Ref<IShellItemArray>, _: Ref<IBindCtx>) -> Result<()> {
        let programa = programa()?;
        let rutas = rutas(elegidos.ok()?)?;
        for grupo in rutas.chunks(JUNTOS) {
            Command::new(&programa).args(grupo).spawn().map_err(|_| E_FAIL)?;
        }
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

/// Windows libera el texto.
fn copiar(texto: &str) -> Result<PWSTR> {
    unsafe { SHStrDupW(&HSTRING::from(texto)) }
}

/// eSign está al lado de esta biblioteca.
fn programa() -> Result<PathBuf> {
    let biblioteca = HMODULE(BIBLIOTECA.load(std::sync::atomic::Ordering::Relaxed));
    let mut ruta = vec![0u16; 32768];
    let largo = unsafe { GetModuleFileNameW(Some(biblioteca), &mut ruta) } as usize;
    if largo == 0 || largo == ruta.len() {
        return Err(E_FAIL.into());
    }
    Ok(PathBuf::from(OsString::from_wide(&ruta[..largo])).with_file_name("eSign.exe"))
}

fn rutas(elegidos: &IShellItemArray) -> Result<Vec<OsString>> {
    let ruta = |i| unsafe {
        let texto = elegidos.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let ruta = OsString::from_wide(texto.as_wide());
        CoTaskMemFree(Some(texto.0.cast()));
        Ok(ruta)
    };
    (0..unsafe { elegidos.GetCount() }?).map(ruta).collect()
}

#[implement(IClassFactory)]
struct Fabrica;

impl IClassFactory_Impl for Fabrica_Impl {
    fn CreateInstance(&self, exterior: Ref<IUnknown>, interfaz: *const GUID, objeto: *mut *mut c_void) -> Result<()> {
        if exterior.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let firmar: IExplorerCommand = Firmar.into();
        unsafe { firmar.query(interfaz, objeto) }.ok()
    }

    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllMain(biblioteca: HINSTANCE, motivo: u32, _: *mut c_void) -> BOOL {
    if motivo == DLL_PROCESS_ATTACH {
        BIBLIOTECA.store(biblioteca.0, std::sync::atomic::Ordering::Relaxed);
    }
    true.into()
}

/// # Safety
/// La llama COM, con dos identificadores y un lugar donde dejar el objeto.
#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(
    clase: *const GUID,
    interfaz: *const GUID,
    objeto: *mut *mut c_void,
) -> HRESULT {
    if clase.is_null() || interfaz.is_null() || objeto.is_null() {
        return E_POINTER;
    }
    unsafe {
        *objeto = std::ptr::null_mut();
        if *clase != CLASE {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let fabrica: IClassFactory = Fabrica.into();
        fabrica.query(interfaz, objeto)
    }
}

/// Queda cargada hasta que Windows cierra el proceso que la aloja, que es suyo y dura poco.
#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

//! La tarjeta de firma digital, por PKCS#11. El PIN se manda una sola vez y nunca se reintenta solo.

use crate::pki::Cert;
use crate::{R, falla};
use cryptoki::context::{CInitializeArgs, CInitializeFlags, Pkcs11};
use cryptoki::error::{Error, RvError};
use cryptoki::mechanism::Mechanism;
use cryptoki::object::{Attribute, AttributeType, ObjectClass};
use cryptoki::session::UserType;
use cryptoki::slot::Slot;
use cryptoki::types::AuthPin;
use std::path::{Path, PathBuf};

/// Lo que la ventana necesita distinguir para decir qué hacer. Los demás errores son solo texto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motivo {
    /// No hay controlador, lector o tarjeta, o dejó de responder: hay que volver a detectarla.
    SinTarjeta,
    /// El PIN está mal. La tarjeta gastó un intento.
    Pin,
    /// El PIN quedó bloqueado o vencido: no sirve reintentar.
    PinInutil,
}

#[derive(Debug)]
pub struct Problema {
    pub motivo: Motivo,
    mensaje: String,
}

impl Problema {
    fn nuevo(motivo: Motivo, mensaje: impl Into<String>) -> Box<dyn std::error::Error> {
        Box::new(Self { motivo, mensaje: mensaje.into() })
    }

    pub fn otra_tarjeta() -> Box<dyn std::error::Error> {
        let mensaje = "La tarjeta cambió. Volvé a detectarla y revisá los datos del certificado.";
        Self::nuevo(Motivo::SinTarjeta, mensaje)
    }

    pub fn motivo_de(e: &(dyn std::error::Error + 'static)) -> Option<Motivo> {
        e.downcast_ref::<Self>().map(|p| p.motivo)
    }
}

impl std::fmt::Display for Problema {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.mensaje)
    }
}

impl std::error::Error for Problema {}

fn al_usar(e: Error) -> Box<dyn std::error::Error> {
    let Error::Pkcs11(codigo, _) = &e else {
        return Problema::nuevo(Motivo::SinTarjeta, e.to_string());
    };
    let (motivo, mensaje) = match codigo {
        RvError::PinIncorrect => (Motivo::Pin, "El PIN es incorrecto. Revisalo antes de volver a intentar."),
        RvError::PinInvalid | RvError::PinLenRange => (Motivo::Pin, "La tarjeta no acepta el formato del PIN."),
        RvError::PinLocked => (Motivo::PinInutil, "El PIN de la tarjeta está bloqueado."),
        RvError::PinExpired => (Motivo::PinInutil, "El PIN de la tarjeta venció."),
        _ => (Motivo::SinTarjeta, "Se perdió la comunicación con la tarjeta. Revisá el lector y volvé a detectarla."),
    };
    Problema::nuevo(motivo, mensaje)
}

/// El controlador, abierto. Al terminar se cierra: si no, el mismo proceso no puede volver a usarlo ni ver otra tarjeta.
struct Controlador(Pkcs11);

impl Controlador {
    fn abrir(ruta: &Path) -> R<Self> {
        precargar(ruta)?;
        let contexto = Pkcs11::new(ruta)?;
        contexto.initialize(CInitializeArgs::new(CInitializeFlags::OS_LOCKING_OK))?;
        Ok(Self(contexto))
    }
}

impl Drop for Controlador {
    fn drop(&mut self) {
        _ = self.0.clone().finalize();
    }
}

pub struct Tarjeta {
    contexto: Controlador,
    ranura: Slot,
    identificador: Vec<u8>,
    pub certificado: Cert,
}

pub fn controladores() -> Vec<PathBuf> {
    if cfg!(windows) {
        let base = |variable: &str, defecto: &str| PathBuf::from(std::env::var_os(variable).unwrap_or(defecto.into()));
        vec![
            base("ProgramFiles", r"C:\Program Files").join(r"Smart Card Middleware\bin\idoPKCS.dll"),
            base("WINDIR", r"C:\Windows").join(r"System32\aetpkss1.dll"),
        ]
    } else if cfg!(target_os = "macos") {
        vec!["/Library/SCMiddleware/libidop11.dylib".into(), "/usr/local/lib/libASEP11.dylib".into()]
    } else {
        vec!["/usr/lib/SCMiddleware/libidop11.so".into()]
    }
}

/// Para las dependencias solo se consulta la carpeta del controlador y System32.
#[cfg(windows)]
fn precargar(ruta: &Path) -> R<()> {
    use windows::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    if !ruta.is_absolute() {
        return crate::falla("La ruta del controlador de la tarjeta no está completa.");
    }
    let busqueda = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
    unsafe { LoadLibraryExW(&windows::core::HSTRING::from(ruta), None, busqueda) }
        .map_err(|e| format!("No se pudo cargar {}: {}", ruta.display(), e.message()))?;
    Ok(())
}

/// Deja cargado el controlador hasta que se cierre eSign. Al terminar un hilo, el sistema llama a la limpieza que el
/// controlador le dejó registrada: si ya no está en memoria, eSign se cierra solo.
#[cfg(unix)]
fn precargar(ruta: &Path) -> R<()> {
    use libloading::os::unix::{Library, RTLD_LOCAL, RTLD_NOW};
    let biblioteca = unsafe { Library::open(Some(ruta), RTLD_NOW | RTLD_LOCAL) }
        .map_err(|e| format!("No se pudo cargar {}: {e}", ruta.display()))?;
    std::mem::forget(biblioteca);
    Ok(())
}

impl Tarjeta {
    pub fn detectar(modulo: Option<PathBuf>) -> R<Self> {
        let rutas: Vec<_> =
            modulo.map_or_else(controladores, |m| vec![m]).into_iter().filter(|r| r.is_file()).collect();
        if rutas.is_empty() {
            return Err(Problema::nuevo(Motivo::SinTarjeta, "No se encontró el controlador de la tarjeta."));
        }
        let mut ultimo = "No se detectó la tarjeta de firma. Revisá que esté en el lector.".to_string();
        for ruta in rutas {
            match Self::buscar(&ruta) {
                Ok(Some(tarjeta)) => return Ok(tarjeta),
                Ok(None) => {}
                Err(e) => {
                    ultimo = match e.downcast_ref::<Error>() {
                        Some(e) => {
                            let detalle = if let Error::Pkcs11(codigo, _) = e { format!("{codigo:?}") } else { e.to_string() };
                            let controlador = ruta.file_name().unwrap_or_default().display();
                            format!("No se pudo leer la tarjeta. Revisá el lector y volvé a intentar. ({controlador}: {detalle})")
                        }
                        None => e.to_string(),
                    }
                }
            }
        }
        Err(Problema::nuevo(Motivo::SinTarjeta, ultimo))
    }

    fn buscar(ruta: &Path) -> R<Option<Self>> {
        let contexto = Controlador::abrir(ruta)?;
        let mut encontrados = Vec::new();
        for ranura in contexto.0.get_slots_with_initialized_token()? {
            let sesion = contexto.0.open_ro_session(ranura)?;
            for objeto in sesion.find_objects(&[Attribute::Class(ObjectClass::CERTIFICATE)])? {
                let (mut der, mut id) = (Vec::new(), Vec::new());
                for a in sesion.get_attributes(objeto, &[AttributeType::Value, AttributeType::Id])? {
                    match a {
                        Attribute::Value(v) => der = v,
                        Attribute::Id(v) => id = v,
                        _ => {}
                    }
                }
                let Ok(certificado) = Cert::leer(&der) else { continue };
                // El de autenticación también está en la tarjeta: el de firma es el de no repudio.
                if certificado.usos().is_some_and(|u| u.non_repudiation()) {
                    encontrados.push((ranura, id, certificado));
                }
            }
        }
        if encontrados.len() > 1 {
            return falla("Hay más de un certificado de firma. Dejá conectada solo la tarjeta que querés usar.");
        }
        Ok(encontrados.pop().map(|(ranura, identificador, certificado)| Self {
            contexto,
            ranura,
            identificador,
            certificado,
        }))
    }

    pub fn aviso_de_pin(&self) -> R<Option<&'static str>> {
        let info = self.contexto.0.get_token_info(self.ranura)?;
        if info.user_pin_locked() {
            return falla("El PIN de la tarjeta está bloqueado.");
        }
        Ok(if info.user_pin_final_try() {
            Some("Queda un solo intento: si el PIN está mal, la tarjeta se bloquea.")
        } else if info.user_pin_count_low() {
            Some("Ya hubo un PIN incorrecto antes.")
        } else {
            None
        })
    }

    /// Firma con RSA PKCS#1 v1.5 y SHA-256.
    pub fn firmar(&self, pin: AuthPin, datos: &[u8]) -> R<Vec<u8>> {
        let sesion = self.contexto.0.open_ro_session(self.ranura).map_err(al_usar)?;
        sesion.login(UserType::User, Some(&pin)).map_err(al_usar)?;
        let plantilla = [Attribute::Class(ObjectClass::PRIVATE_KEY), Attribute::Id(self.identificador.clone())];
        let claves = sesion.find_objects(&plantilla).map_err(al_usar)?;
        let [clave] = claves[..] else {
            return falla(format!("Se esperaba una clave para el certificado y hay {}.", claves.len()));
        };
        let firma = sesion.sign(&Mechanism::Sha256RsaPkcs, clave, datos);
        _ = sesion.logout();
        firma.map_err(al_usar)
    }
}

#[cfg(all(windows, test))]
#[test]
fn exige_ruta_completa_del_controlador() {
    let error = precargar(Path::new("controlador.dll")).unwrap_err();
    assert!(error.to_string().contains("ruta del controlador"));
}

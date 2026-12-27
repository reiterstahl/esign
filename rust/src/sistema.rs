//! Lo que cambia entre Windows y macOS al trabajar con GAUDI: carpetas, procedencia de los archivos y el propio agente.

use crate::{R, falla};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Las copias para GAUDI se borran solas después de un día.
const VENCIMIENTO: Duration = Duration::from_secs(24 * 3600);

/// La carpeta de eSign en la cuenta de la persona.
pub fn carpeta_datos() -> PathBuf {
    let casa = std::env::home_dir().unwrap_or_default();
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map_or_else(|| casa.join("AppData").join("Local"), PathBuf::from)
    } else if cfg!(target_os = "macos") {
        casa.join("Library").join("Application Support")
    } else {
        std::env::var_os("XDG_DATA_HOME").map_or_else(|| casa.join(".local").join("share"), PathBuf::from)
    }
    .join("eSign")
}

/// Windows también busca las DLL en la carpeta actual, que al abrir un PDF desde el Explorador es la del documento. Así, un
/// controlador que cargue algo por su nombre no toma una DLL que alguien dejó en Descargas. Va antes de cargar nada.
#[cfg(windows)]
pub fn no_buscar_dll_en_la_carpeta_actual() -> R<()> {
    use windows::Win32::System::LibraryLoader::SetDllDirectoryW;
    // Vacío saca la carpeta actual. Nulo, en cambio, devuelve el orden de siempre.
    Ok(unsafe { SetDllDirectoryW(windows::core::w!("")) }?)
}

/// En macOS tiene que ser visible, porque la persona arrastra la copia desde el Finder, y fuera de las carpetas que macOS
/// protege con un permiso aparte.
pub fn carpeta_gaudi() -> PathBuf {
    if cfg!(target_os = "macos") {
        std::env::home_dir().unwrap_or_default().join("eSign").join("GAUDI")
    } else {
        carpeta_datos().join("GAUDI")
    }
}

/// Un archivo en su propia carpeta, porque GAUDI puede dejar el firmado al lado con otro nombre.
pub struct Copia {
    pub archivo: PathBuf,
    zona: Option<Vec<u8>>,
}

impl Copia {
    /// `nombre` recibe el identificador de la solicitud, para que dos copias no se confundan en la lista del agente.
    pub fn crear(base: &Path, contenido: &[u8], origen: Option<&Path>, nombre: impl FnOnce(&str) -> String) -> R<Self> {
        let zona = origen.map(leer_zona).transpose()?.flatten();
        fs::create_dir_all(base)?;
        let id = al_azar()?;
        let carpeta = base.join(format!("firma-{id}"));
        fs::create_dir(&carpeta)?;
        let archivo = carpeta.join(nombre(&id));
        let copia = Self { archivo, zona };
        match escribir_nuevo(&copia.archivo, contenido).and_then(|()| copia.marcar(&copia.archivo)) {
            Ok(()) => Ok(copia),
            Err(e) => {
                copia.borrar();
                Err(e.into())
            }
        }
    }

    pub fn carpeta(&self) -> &Path {
        self.archivo.parent().expect("tiene su carpeta")
    }

    fn marcar(&self, ruta: &Path) -> io::Result<()> {
        self.zona.as_ref().map_or(Ok(()), |z| conservar_zona(ruta, z))
    }

    /// Deja el resultado en su destino, completo o nada, y nunca encima de otro archivo.
    pub fn publicar(&self, contenido: &[u8], destino: &Path) -> R<()> {
        let carpeta = destino.parent().ok_or("El destino no tiene carpeta.")?;
        let temporal = carpeta.join(format!(".firma-{}.tmp", al_azar()?));
        let hecho = escribir_nuevo(&temporal, contenido)
            .and_then(|()| self.marcar(&temporal))
            .and_then(|()| mover_sin_reemplazar(&temporal, destino));
        _ = fs::remove_file(&temporal);
        match hecho {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => falla("Ya existe un archivo con ese nombre."),
            otro => Ok(otro?),
        }
    }

    pub fn borrar(self) {
        _ = fs::remove_dir_all(self.carpeta());
    }
}

/// Guarda la copia firmada de `origen`: completa o nada, sin reemplazar ningún archivo y con su misma procedencia.
pub fn guardar_firmado(contenido: &[u8], destino: &Path, origen: &Path) -> R<()> {
    Copia { archivo: origen.to_path_buf(), zona: leer_zona(origen)? }.publicar(contenido, destino)
}

fn al_azar() -> R<String> {
    let mut azar = [0; 4];
    getrandom::fill(&mut azar).map_err(|e| e.to_string())?;
    Ok(crate::pdf::hexadecimal(&azar))
}

fn escribir_nuevo(ruta: &Path, contenido: &[u8]) -> io::Result<()> {
    let mut archivo = OpenOptions::new().write(true).create_new(true).open(ruta)?;
    archivo.write_all(contenido)?;
    archivo.sync_all()
}

#[cfg(windows)]
fn mover_sin_reemplazar(temporal: &Path, destino: &Path) -> io::Result<()> {
    use windows::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    use windows::core::HSTRING;
    // `fs::rename` reemplaza lo que haya; sin MOVEFILE_REPLACE_EXISTING, Windows se niega.
    unsafe { MoveFileExW(&HSTRING::from(temporal), &HSTRING::from(destino), MOVEFILE_WRITE_THROUGH) }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))
}

#[cfg(not(windows))]
fn mover_sin_reemplazar(temporal: &Path, destino: &Path) -> io::Result<()> {
    // Un enlace duro publica el archivo completo de una vez y no reemplaza nada.
    match fs::hard_link(temporal, destino) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {
            // Las unidades FAT y exFAT, comunes en memorias USB, no admiten enlaces duros.
            escribir_nuevo(destino, &fs::read(temporal)?).inspect_err(|e| {
                if e.kind() != io::ErrorKind::AlreadyExists {
                    _ = fs::remove_file(destino);
                }
            })
        }
        otro => otro,
    }
}

/// Windows anota de dónde vino un archivo en un flujo aparte, `Zone.Identifier`. Las unidades FAT o de red no lo tienen.
fn sin_flujos(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound || matches!(e.raw_os_error(), Some(1 | 50 | 87 | 123))
}

fn flujo_de_zona(ruta: &Path) -> PathBuf {
    let mut nombre = ruta.as_os_str().to_owned();
    nombre.push(":Zone.Identifier");
    nombre.into()
}

fn leer_zona(ruta: &Path) -> io::Result<Option<Vec<u8>>> {
    if !cfg!(windows) {
        return Ok(None);
    }
    match fs::read(flujo_de_zona(ruta)) {
        Ok(zona) => Ok(Some(zona)),
        Err(e) if sin_flujos(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

fn conservar_zona(ruta: &Path, zona: &[u8]) -> io::Result<()> {
    // La copia firmada vale más que la marca: no se pierde una firma por guardarla en una memoria USB.
    match fs::write(flujo_de_zona(ruta), zona) {
        Err(e) if !sin_flujos(&e) => Err(e),
        _ => Ok(()),
    }
}

/// Borra las solicitudes de más de un día. Solo toca carpetas con el nombre que les pone eSign.
pub fn limpiar_copias(base: &Path) {
    for carpeta in [base.to_path_buf(), base.join("Office")] {
        for entrada in fs::read_dir(carpeta).into_iter().flatten().flatten() {
            let nombre = entrada.file_name();
            let propia = nombre.to_str().and_then(|n| n.strip_prefix("firma-")).is_some_and(|id| {
                id.len() == 8 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            });
            // `file_type` no sigue enlaces: una carpeta enlazada desde otro lado no se borra.
            let es_carpeta = entrada.file_type().is_ok_and(|t| t.is_dir());
            let vencida = entrada
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|m| m.elapsed().is_ok_and(|pasado| pasado > VENCIMIENTO));
            if propia && es_carpeta && vencida {
                _ = fs::remove_dir_all(entrada.path());
            }
        }
    }
}

/// Le entrega la copia al Agente GAUDI. En macOS el agente no recibe archivos: se abre y la persona arrastra la copia.
/// Si no pudo, muestra la copia en su carpeta y devuelve `false`.
pub fn iniciar_gaudi(archivo: &Path) -> bool {
    if cfg!(target_os = "macos") {
        abrir_agente();
    } else if agente::firmar(archivo) {
        return true;
    }
    _ = mostrar_en_carpeta(archivo);
    false
}

pub fn abrir_agente() -> bool {
    agente::abrir()
}

#[cfg(windows)]
pub fn mostrar_en_carpeta(archivo: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    let explorador = PathBuf::from(std::env::var_os("WINDIR").unwrap_or(r"C:\Windows".into())).join("explorer.exe");
    // El explorador quiere las comillas solo alrededor de la ruta.
    std::process::Command::new(explorador).raw_arg(format!("/select,\"{}\"", archivo.display())).spawn().map(|_| ())
}

#[cfg(not(windows))]
pub fn mostrar_en_carpeta(archivo: &Path) -> io::Result<()> {
    std::process::Command::new("/usr/bin/open").args(["-R", "--"]).arg(archivo).status().map(|_| ())
}

#[cfg(windows)]
mod agente {
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::channel;
    use std::time::Duration;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::{IShellDispatch, Shell};
    use windows::core::{BSTR, HSTRING, Result};

    const ESPERA: Duration = Duration::from_secs(15);

    /// Elige «Agente GAUDI Firmar» en el menú contextual del archivo, como lo haría la persona.
    pub fn firmar(archivo: &Path) -> bool {
        let archivo = archivo.to_path_buf();
        en_su_hilo(move || unsafe { elegir_del_menu(archivo) })
    }

    pub fn abrir() -> bool {
        en_su_hilo(|| unsafe { abrir_desde_inicio() })
    }

    /// El menú contextual necesita un hilo con COM propio, y una extensión trabada no tiene que trabar a eSign.
    fn en_su_hilo(tarea: impl FnOnce() -> Result<bool> + Send + 'static) -> bool {
        let (aviso, resultado) = channel();
        std::thread::spawn(move || {
            let iniciado = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            _ = aviso.send(iniciado && tarea().unwrap_or(false));
            if iniciado {
                unsafe { CoUninitialize() };
            }
        });
        resultado.recv_timeout(ESPERA).unwrap_or(false)
    }

    fn texto(t: &std::ffi::OsStr) -> BSTR {
        BSTR::from_wide(&HSTRING::from(t))
    }

    fn leer(t: BSTR) -> String {
        String::from_utf16_lossy(&t)
    }

    unsafe fn elegir_del_menu(archivo: PathBuf) -> Result<bool> {
        let (Some(carpeta), Some(nombre)) = (archivo.parent(), archivo.file_name()) else { return Ok(false) };
        unsafe {
            let shell: IShellDispatch = CoCreateInstance(&Shell, None, CLSCTX_INPROC_SERVER)?;
            let item = shell.NameSpace(&VARIANT::from(texto(carpeta.as_os_str())))?.ParseName(&texto(nombre))?;
            let acciones = item.Verbs()?;
            for i in 0..acciones.Count()? {
                let accion = acciones.Item(&VARIANT::from(i))?;
                if leer(accion.Name()?).replace('&', "").trim() == "Agente GAUDI Firmar" {
                    accion.DoIt()?;
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    unsafe fn abrir_desde_inicio() -> Result<bool> {
        unsafe {
            let shell: IShellDispatch = CoCreateInstance(&Shell, None, CLSCTX_INPROC_SERVER)?;
            let aplicaciones = shell.NameSpace(&VARIANT::from("shell:AppsFolder"))?.Items()?;
            for i in 0..aplicaciones.Count()? {
                let aplicacion = aplicaciones.Item(&VARIANT::from(i))?;
                if ["Agente GAUDI", "GAUDI"].contains(&leer(aplicacion.Name()?).as_str()) {
                    aplicacion.InvokeVerb(&VARIANT::default())?;
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

#[cfg(not(windows))]
mod agente {
    use std::path::Path;

    pub fn firmar(_: &Path) -> bool {
        false
    }

    /// El identificador del Agente GAUDI para macOS (docs/macos-reconocimiento.md).
    pub fn abrir() -> bool {
        cfg!(target_os = "macos")
            && std::process::Command::new("/usr/bin/open")
                .args(["-b", "com.bccr.Firmador-BCCR-Bmac.CFBundleIdentifier"])
                .output()
                .is_ok_and(|r| r.status.success())
    }
}

/// Abre un archivo o una página con el programa que la persona usa para eso.
#[cfg(windows)]
pub fn abrir(que: &std::ffi::OsStr) -> std::result::Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};
    let codigo =
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(que), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    // Los valores hasta 32 son errores.
    if codigo.0 as usize > 32 { Ok(()) } else { Err("Windows no encontró con qué abrirlo.".into()) }
}

#[cfg(not(windows))]
pub fn abrir(que: &std::ffi::OsStr) -> std::result::Result<(), String> {
    let programa = if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" };
    match std::process::Command::new(programa).arg(que).status() {
        Ok(s) if s.success() => Ok(()),
        _ => Err("No se encontró con qué abrirlo.".into()),
    }
}

/// Lee un archivo que otro programa puede estar escribiendo: solo sirve si no cambió mientras se leía.
pub fn leer_estable(ruta: &Path) -> io::Result<Option<Vec<u8>>> {
    let estado = |f: &File| f.metadata().and_then(|m| Ok((m.len(), m.modified()?)));
    let mut archivo = File::open(ruta)?;
    let antes = estado(&archivo)?;
    let mut contenido = Vec::new();
    io::Read::read_to_end(&mut archivo, &mut contenido)?;
    let igual = estado(&File::open(ruta)?)? == antes && contenido.len() as u64 == antes.0;
    Ok(igual.then_some(contenido))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::time::SystemTime;

    fn base() -> PathBuf {
        let base = std::env::temp_dir().join(format!("esign-{}", al_azar().unwrap()));
        fs::create_dir(&base).unwrap();
        base
    }

    #[test]
    fn publica_sin_reemplazar() {
        let base = base();
        let copia = Copia::crear(&base, b"copia", None, |id| format!("para-gaudi-{id}.pdf")).unwrap();
        assert_eq!(leer_estable(&copia.archivo).unwrap().unwrap(), b"copia");
        let destino = base.join("firmado.pdf");
        copia.publicar(b"firmado", &destino).unwrap();
        assert!(copia.publicar(b"otro", &destino).unwrap_err().to_string().contains("Ya existe"));
        assert_eq!(fs::read(&destino).unwrap(), b"firmado");
        copia.borrar();
        assert_eq!(fs::read_dir(&base).unwrap().count(), 1, "quedaron archivos temporales");
        fs::remove_dir_all(base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn conserva_la_procedencia() {
        let base = base();
        let origen = base.join("bajado.pdf");
        fs::write(&origen, b"x").unwrap();
        fs::write(flujo_de_zona(&origen), b"[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
        let copia = Copia::crear(&base, b"copia", Some(&origen), |id| format!("{id}.pdf")).unwrap();
        copia.publicar(b"firmado", &base.join("firmado.pdf")).unwrap();
        assert_eq!(leer_zona(&copia.archivo).unwrap().unwrap(), b"[ZoneTransfer]\r\nZoneId=3\r\n");
        // Wine guarda el flujo como un archivo suelto y no lo mueve con el documento.
        let emulado = fs::read_dir(&base).unwrap().any(|e| e.unwrap().file_name() == "bajado.pdf:Zone.Identifier");
        if !emulado {
            let firmado = leer_zona(&base.join("firmado.pdf")).unwrap();
            assert_eq!(firmado.unwrap(), b"[ZoneTransfer]\r\nZoneId=3\r\n");
        }
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn limpia_solo_lo_vencido_y_propio() {
        let base = base();
        let ayer = SystemTime::now() - Duration::from_secs(25 * 3600);
        for (nombre, vieja) in [
            ("firma-vencida1", true),
            ("Office/firma-vencida2", true),
            ("firma-reciente", false),
            ("firma-documentos", true),
            ("otra", true),
        ] {
            let carpeta = base.join(nombre);
            fs::create_dir_all(&carpeta).unwrap();
            fs::write(carpeta.join("a.pdf"), b"a").unwrap();
            if vieja {
                // En Windows hace falta permiso de escritura y FILE_FLAG_BACKUP_SEMANTICS para abrir una carpeta.
                #[cfg(windows)]
                let carpeta = {
                    use std::os::windows::fs::OpenOptionsExt;
                    OpenOptions::new().write(true).custom_flags(0x0200_0000).open(&carpeta).unwrap()
                };
                #[cfg(not(windows))]
                let carpeta = File::open(&carpeta).unwrap();
                carpeta.set_modified(ayer).unwrap();
            }
        }
        limpiar_copias(&base);
        assert!(!base.join("firma-vencida1").exists() && !base.join("Office/firma-vencida2").exists());
        for nombre in ["firma-reciente", "firma-documentos", "otra"] {
            assert!(base.join(nombre).is_dir(), "{nombre}");
        }
        fs::remove_dir_all(base).unwrap();
    }
}

/// La carpeta actual es de todo el proceso, así que la prueba se corre a sí misma aparte, parada donde está la DLL.
#[cfg(all(windows, test))]
#[test]
fn no_carga_una_dll_de_la_carpeta_actual() {
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::LoadLibraryW;
    use windows::core::w;
    if std::env::var_os("ESIGN_PRUEBA_DLL").is_some() {
        let cargar = || unsafe { LoadLibraryW(w!("esign-ajena.dll")) };
        unsafe { FreeLibrary(cargar().expect("sin la protección tenía que cargarla")) }.unwrap();
        no_buscar_dll_en_la_carpeta_actual().unwrap();
        assert!(cargar().is_err(), "cargó la DLL de la carpeta actual");
        return;
    }
    let carpeta = std::env::temp_dir().join(format!("esign-dll-{}", std::process::id()));
    fs::create_dir_all(&carpeta).unwrap();
    let sistema = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    fs::copy(sistema.join("version.dll"), carpeta.join("esign-ajena.dll")).unwrap();
    let salida = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "sistema::no_carga_una_dll_de_la_carpeta_actual"])
        .current_dir(&carpeta)
        .env("ESIGN_PRUEBA_DLL", "1")
        .output()
        .unwrap();
    _ = fs::remove_dir_all(&carpeta);
    let texto = String::from_utf8_lossy(&salida.stdout);
    assert!(salida.status.success() && texto.contains("1 passed"), "{texto}");
}

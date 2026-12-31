//! Lo que cambia entre Windows y macOS al trabajar con GAUDI: carpetas, procedencia de los archivos y el propio agente.

use crate::{R, falla};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MARCA: &str = ".esign";
/// Las copias de trabajo sin cambios vencen después de un día.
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

/// Solo para las carpetas propias de eSign. También protege perfiles de versiones anteriores.
/// El cambio de permisos se hace sobre la carpeta abierta, sin seguir un enlace en su lugar.
#[cfg(unix)]
pub fn preparar_perfil(carpeta: &Path) -> io::Result<()> {
    if !carpeta.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    fs::DirBuilder::new().recursive(true).mode(0o700).create(carpeta)?;
    let directorio = File::options().read(true).custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW).open(carpeta)?;
    let datos = directorio.metadata()?;
    if datos.uid() != unsafe { libc::geteuid() } {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    if datos.permissions().mode() & 0o777 != 0o700 {
        directorio.set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// El temporal se crea de forma exclusiva junto al destino, con modo 0600 en Unix.
/// Si falla la escritura o el reemplazo, se conserva la versión anterior.
pub fn guardar_privado(ruta: &Path, datos: &[u8]) -> io::Result<()> {
    let carpeta = ruta.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(carpeta)?;
    let mut temporal = tempfile::NamedTempFile::new_in(carpeta)?;
    temporal.write_all(datos)?;
    temporal.persist(ruta).map_err(|e| e.error)?;
    Ok(())
}

/// Un archivo en su propia carpeta, porque GAUDI puede dejar el firmado al lado con otro nombre.
pub struct Copia {
    pub archivo: PathBuf,
    zona: Option<Vec<u8>>,
    /// Los permisos del original. Solo se usan en Unix.
    #[cfg_attr(windows, allow(dead_code))]
    modo: Option<u32>,
}

impl Copia {
    /// `nombre` recibe el identificador de la solicitud, para que dos copias no se confundan en la lista del agente.
    pub fn crear(base: &Path, contenido: &[u8], origen: Option<&Path>, nombre: impl FnOnce(&str) -> String) -> R<Self> {
        let zona = origen.map(leer_zona).transpose()?.flatten();
        let modo = origen.and_then(leer_modo);
        #[cfg(unix)]
        if base.parent().is_some_and(Path::is_symlink) {
            return falla("La carpeta de GAUDI no puede estar en un enlace.");
        }
        #[cfg(unix)]
        preparar_perfil(base)?;
        #[cfg(windows)]
        fs::create_dir_all(base)?;
        let id = al_azar()?;
        let carpeta = base.join(format!("firma-{id}"));
        #[cfg(unix)]
        fs::DirBuilder::new().mode(0o700).create(&carpeta)?;
        #[cfg(windows)]
        fs::create_dir(&carpeta)?;
        let nombre = nombre(&id);
        if Path::new(&nombre).file_name() != Some(nombre.as_ref()) || nombre == MARCA {
            _ = fs::remove_dir(&carpeta);
            return falla("El nombre de la copia de GAUDI no es válido.");
        }
        let archivo = carpeta.join(&nombre);
        let copia = Self { archivo, zona, modo };
        let marca = huella_copia(&nombre).chain_update(contenido).finalize();
        match escribir_nuevo(&copia.archivo, contenido)
            .and_then(|_| copia.marcar(&copia.archivo))
            .and_then(|()| escribir_nuevo(&carpeta.join(MARCA), &marca))
        {
            Ok(_) => Ok(copia),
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
        let archivo = escribir_nuevo(&temporal, contenido)?;
        #[cfg(windows)]
        let hecho = {
            drop(archivo);
            self.marcar(&temporal).and_then(|()| mover_sin_reemplazar(&temporal, destino))
        };
        #[cfg(unix)]
        let hecho = mover_sin_reemplazar(&temporal, destino, archivo, contenido);
        _ = fs::remove_file(&temporal);
        #[cfg(unix)]
        let hecho = hecho.map(|salida| {
            // El nombre en una carpeta compartida puede cambiar. Ajustar solo el archivo que creamos.
            if let Some(modo) = self.modo {
                _ = salida.set_permissions(fs::Permissions::from_mode(modo | 0o600));
            }
        });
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
    Copia { archivo: origen.to_path_buf(), zona: leer_zona(origen)?, modo: leer_modo(origen) }.publicar(contenido, destino)
}

/// Solo lectura y escritura: un PDF no se ejecuta.
#[cfg(unix)]
fn leer_modo(ruta: &Path) -> Option<u32> {
    fs::metadata(ruta).ok().map(|m| m.permissions().mode() & 0o666)
}

#[cfg(windows)]
fn leer_modo(_: &Path) -> Option<u32> {
    None
}

fn al_azar() -> R<String> {
    let mut azar = [0; 4];
    getrandom::fill(&mut azar).map_err(|e| e.to_string())?;
    Ok(crate::pdf::hexadecimal(&azar))
}

fn escribir_nuevo(ruta: &Path, contenido: &[u8]) -> io::Result<File> {
    let mut opciones = OpenOptions::new();
    #[cfg(unix)]
    opciones.mode(0o600);
    let mut archivo = opciones.write(true).create_new(true).open(ruta)?;
    // Si falló la creación, el archivo era de otro y nunca se intenta borrarlo.
    if let Err(e) = archivo.write_all(contenido).and_then(|()| archivo.sync_all()) {
        drop(archivo);
        _ = fs::remove_file(ruta);
        return Err(e);
    }
    Ok(archivo)
}

#[cfg(windows)]
fn mover_sin_reemplazar(temporal: &Path, destino: &Path) -> io::Result<()> {
    use windows::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    use windows::core::HSTRING;
    // `fs::rename` reemplaza lo que haya; sin MOVEFILE_REPLACE_EXISTING, Windows se niega.
    unsafe { MoveFileExW(&HSTRING::from(temporal), &HSTRING::from(destino), MOVEFILE_WRITE_THROUGH) }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))
}

#[cfg(unix)]
fn mover_sin_reemplazar(temporal: &Path, destino: &Path, archivo: File, contenido: &[u8]) -> io::Result<File> {
    // El enlace duro publica de una vez el mismo archivo que seguimos teniendo abierto.
    match fs::hard_link(temporal, destino) {
        Ok(()) => Ok(archivo),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        // En FAT y exFAT hay que crear otro archivo. Se usan los bytes ya verificados en memoria.
        Err(_) => escribir_nuevo(destino, contenido),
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

/// La marca identifica la copia de trabajo. Si GAUDI ya la reemplazó por una respuesta,
/// se conserva, aunque la aplicación se haya cerrado antes de verificarla.
fn huella_copia(nombre: &str) -> Sha256 {
    Sha256::new().chain_update(nombre.as_bytes()).chain_update([0])
}

fn carpeta_real(ruta: &Path) -> bool {
    fs::symlink_metadata(ruta).is_ok_and(|m| {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
            if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                return false;
            }
        }
        m.is_dir()
    })
}

fn limpiar_solicitud(carpeta: &Path) -> io::Result<()> {
    let marca = carpeta.join(MARCA);
    let datos = fs::symlink_metadata(&marca)?;
    if !datos.is_file() || datos.len() != 32 || !datos.modified()?.elapsed().is_ok_and(|d| d > VENCIMIENTO) {
        return Ok(());
    }
    let esperada = fs::read(&marca)?;
    for entrada in fs::read_dir(carpeta)? {
        let entrada = entrada?;
        let nombre = entrada.file_name();
        let Some(nombre) = nombre.to_str() else { continue };
        if nombre == MARCA || !entrada.file_type()?.is_file() {
            continue;
        }
        let mut huella = huella_copia(nombre);
        io::copy(&mut File::open(entrada.path())?, &mut huella)?;
        if huella.finalize()[..] == esperada {
            fs::remove_file(entrada.path())?;
            fs::remove_file(marca)?;
            // Solo si quedó vacía. La persona puede haber guardado otros archivos al lado.
            _ = fs::remove_dir(carpeta);
            break;
        }
    }
    Ok(())
}

/// Al iniciar, solo se retiran copias reconocidas y sin cambios de hace más de un día.
pub fn limpiar_copias(base: &Path) {
    if !base.is_absolute() || base.parent().is_some_and(Path::is_symlink) || !carpeta_real(base) {
        return;
    }
    for carpeta in [base.to_path_buf(), base.join("Office")] {
        if !carpeta_real(&carpeta) {
            continue;
        }
        for entrada in fs::read_dir(carpeta).into_iter().flatten().flatten() {
            let nombre = entrada.file_name();
            let propia = nombre
                .to_str()
                .and_then(|n| n.strip_prefix("firma-"))
                .is_some_and(|id| id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()));
            if propia && carpeta_real(&entrada.path()) {
                _ = limpiar_solicitud(&entrada.path());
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

/// Si el Agente GAUDI para Windows está instalado: agrega su opción al menú contextual de los PDF, y para verla hace falta
/// uno. Se crea en `carpeta` y se borra enseguida. `None` si Windows no contestó.
#[cfg(windows)]
pub fn hay_agente(carpeta: &Path) -> Option<bool> {
    fs::create_dir_all(carpeta).ok()?;
    let muestra = tempfile::Builder::new().prefix("eSign-").suffix(".pdf").tempfile_in(carpeta).ok()?;
    agente::esta(muestra.path())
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
        en_su_hilo(move || unsafe { buscar_en_el_menu(archivo, true) }).unwrap_or(false)
    }

    pub fn esta(archivo: &Path) -> Option<bool> {
        let archivo = archivo.to_path_buf();
        en_su_hilo(move || unsafe { buscar_en_el_menu(archivo, false) })
    }

    pub fn abrir() -> bool {
        en_su_hilo(|| unsafe { abrir_desde_inicio() }).unwrap_or(false)
    }

    /// El menú contextual necesita un hilo con COM propio, y una extensión trabada no tiene que trabar a eSign.
    fn en_su_hilo(tarea: impl FnOnce() -> Result<bool> + Send + 'static) -> Option<bool> {
        let (aviso, resultado) = channel();
        std::thread::spawn(move || {
            let iniciado = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            _ = aviso.send(if iniciado { tarea().ok() } else { None });
            if iniciado {
                unsafe { CoUninitialize() };
            }
        });
        resultado.recv_timeout(ESPERA).ok().flatten()
    }

    fn texto(t: &std::ffi::OsStr) -> BSTR {
        BSTR::from_wide(&HSTRING::from(t))
    }

    fn leer(t: BSTR) -> String {
        String::from_utf16_lossy(&t)
    }

    unsafe fn buscar_en_el_menu(archivo: PathBuf, elegir: bool) -> Result<bool> {
        let (Some(carpeta), Some(nombre)) = (archivo.parent(), archivo.file_name()) else { return Ok(false) };
        unsafe {
            let shell: IShellDispatch = CoCreateInstance(&Shell, None, CLSCTX_INPROC_SERVER)?;
            let item = shell.NameSpace(&VARIANT::from(texto(carpeta.as_os_str())))?.ParseName(&texto(nombre))?;
            let acciones = item.Verbs()?;
            for i in 0..acciones.Count()? {
                let accion = acciones.Item(&VARIANT::from(i))?;
                if leer(accion.Name()?).replace('&', "").trim() == "Agente GAUDI Firmar" {
                    if elegir {
                        accion.DoIt()?;
                    }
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
        let temporal = std::env::temp_dir();
        #[cfg(unix)]
        let temporal = temporal.canonicalize().unwrap();
        let base = temporal.join(format!("esign-{}", al_azar().unwrap()));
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

    fn vencer(copia: &Copia) {
        let ayer = SystemTime::now() - Duration::from_secs(25 * 3600);
        OpenOptions::new().write(true).open(copia.carpeta().join(MARCA)).unwrap().set_modified(ayer).unwrap();
    }

    #[test]
    fn limpia_solo_lo_vencido_y_propio() {
        let temporal = tempfile::tempdir().unwrap();
        let base = temporal.path().join("GAUDI");
        let preparar = || Copia::crear(&base, b"original", None, |id| format!("para-gaudi-{id}.pdf")).unwrap();
        let vencida = preparar();
        let reciente = preparar();
        let firmada = preparar();
        let con_otro = preparar();
        let office = Copia::crear(&base.join("Office"), b"original", None, |_| "notas.xlsx".into()).unwrap();
        for copia in [&vencida, &firmada, &con_otro, &office] {
            vencer(copia);
        }
        fs::write(&firmada.archivo, b"respuesta").unwrap();
        let otro = con_otro.carpeta().join("otro.pdf");
        fs::write(&otro, b"original").unwrap();
        let ajena = base.join("firma-01234567");
        fs::create_dir(&ajena).unwrap();
        fs::write(ajena.join("personal.pdf"), b"personal").unwrap();

        limpiar_copias(&base);
        assert!(!vencida.carpeta().exists() && !office.carpeta().exists());
        assert!(!con_otro.archivo.exists());
        assert_eq!(fs::read(otro).unwrap(), b"original");
        assert_eq!(fs::read(firmada.archivo).unwrap(), b"respuesta");
        assert_eq!(fs::read(reciente.archivo).unwrap(), b"original");
        assert_eq!(fs::read(ajena.join("personal.pdf")).unwrap(), b"personal");
    }

    #[cfg(unix)]
    #[test]
    fn el_perfil_y_las_copias_son_privados_y_el_resultado_sigue_al_original() {
        let temporal = tempfile::tempdir().unwrap();
        let perfil = temporal.path().join("eSign");
        fs::create_dir(&perfil).unwrap();
        fs::set_permissions(&perfil, fs::Permissions::from_mode(0o755)).unwrap();
        preparar_perfil(&perfil).unwrap();
        let datos = perfil.join("identidad.json");
        fs::write(&datos, b"antes").unwrap();
        fs::set_permissions(&datos, fs::Permissions::from_mode(0o644)).unwrap();
        guardar_privado(&datos, b"ahora").unwrap();
        let base = perfil.join("GAUDI");
        let original = temporal.path().join("contrato.pdf");
        fs::write(&original, b"original").unwrap();
        for (modo, esperado) in [(0o644, 0o644), (0o600, 0o600), (0o664, 0o664), (0o444, 0o644), (0o755, 0o644)] {
            fs::set_permissions(&original, fs::Permissions::from_mode(modo)).unwrap();
            let copia = Copia::crear(&base, b"copia", Some(&original), |_| "copia.pdf".into()).unwrap();
            assert_eq!(fs::metadata(&copia.archivo).unwrap().permissions().mode() & 0o777, 0o600);
            let salidas = [temporal.path().join("con-gaudi.pdf"), temporal.path().join("con-tarjeta.pdf")];
            copia.publicar(b"firmado", &salidas[0]).unwrap();
            guardar_firmado(b"firmado", &salidas[1], &original).unwrap();
            for salida in salidas {
                assert_eq!(fs::metadata(&salida).unwrap().permissions().mode() & 0o777, esperado, "{modo:o}");
                fs::remove_file(salida).unwrap();
            }
        }
        let copia = Copia::crear(&base, b"copia", None, |_| "copia.pdf".into()).unwrap();
        for carpeta in [perfil.as_path(), &base, copia.carpeta()] {
            assert_eq!(fs::metadata(carpeta).unwrap().permissions().mode() & 0o777, 0o700);
        }
        for archivo in [datos, copia.archivo] {
            assert_eq!(fs::metadata(archivo).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[cfg(unix)]
    #[test]
    fn con_o_sin_enlace_se_conserva_abierto_el_archivo_publicado() {
        let carpeta = tempfile::tempdir().unwrap();
        let temporal = carpeta.path().join("temporal");
        let destino = carpeta.path().join("firmado.pdf");
        for sin_enlace in [false, true] {
            let archivo = escribir_nuevo(&temporal, b"original").unwrap();
            if sin_enlace {
                // Sin nombre, no se puede crear el enlace y hay que escribir la copia.
                fs::remove_file(&temporal).unwrap();
            }
            let salida = mover_sin_reemplazar(&temporal, &destino, archivo, b"original").unwrap();
            let publicado = fs::metadata(&destino).unwrap();
            assert_eq!(salida.metadata().unwrap().ino(), publicado.ino());
            assert_eq!(fs::read(&destino).unwrap(), b"original");
            fs::remove_file(&destino).unwrap();
            if !sin_enlace {
                fs::remove_file(&temporal).unwrap();
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn un_destino_existente_conserva_sus_permisos() {
        let carpeta = tempfile::tempdir().unwrap();
        let original = carpeta.path().join("original.pdf");
        let salida = carpeta.path().join("firmado.pdf");
        fs::write(&original, b"original").unwrap();
        fs::set_permissions(&original, fs::Permissions::from_mode(0o664)).unwrap();
        fs::write(&salida, b"anterior").unwrap();
        fs::set_permissions(&salida, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(guardar_firmado(b"nuevo", &salida, &original).is_err());
        assert_eq!(fs::metadata(&salida).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read(salida).unwrap(), b"anterior");
    }

    #[cfg(unix)]
    #[test]
    fn no_sigue_enlaces_en_el_perfil_ni_en_la_limpieza() {
        use std::os::unix::fs::symlink;
        let temporal = tempfile::tempdir().unwrap();
        let base = temporal.path().join("GAUDI");
        let otra = temporal.path().join("otra");
        let copia = Copia::crear(&otra, b"copia", None, |_| "copia.pdf".into()).unwrap();
        vencer(&copia);
        symlink(&otra, &base).unwrap();
        assert!(preparar_perfil(&base).is_err());
        limpiar_copias(&base);
        assert!(copia.archivo.exists());
        fs::remove_file(&base).unwrap();
        fs::create_dir(&base).unwrap();
        symlink(&otra, base.join("Office")).unwrap();
        symlink(copia.carpeta(), base.join("firma-01234567")).unwrap();
        limpiar_copias(&base);
        assert!(copia.archivo.exists());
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

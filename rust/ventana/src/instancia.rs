//! Una sola ventana de eSign instalada. El Explorador abre un proceso por archivo: el primero se queda con la ventana y los
//! demás le pasan sus rutas por un canal del mismo usuario y terminan.

use std::fs::{File, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAXIMO: u32 = 64 * 1024;
const RECIBIDO: &[u8; 2] = b"ok";

/// La ruta de eSign si corre desde una instalación de Velopack. La versión portátil no toca nada del sistema.
pub fn instalada() -> Option<PathBuf> {
    let ejecutable = std::env::current_exe().ok()?;
    let carpeta = ejecutable.parent()?;
    let current = carpeta.file_name()?.eq_ignore_ascii_case("current");
    (current && carpeta.parent()?.join("Update.exe").is_file()).then_some(ejecutable)
}

/// Mientras exista, ningún otro proceso puede tomar el mismo cerrojo. Es el archivo que usa la versión en Python, así que
/// tampoco conviven las dos.
pub struct Cerrojo(#[allow(dead_code)] File);

/// `None` si ya lo tiene otro proceso.
pub fn tomar(carpeta: &Path, nombre: &str) -> io::Result<Option<Cerrojo>> {
    std::fs::create_dir_all(carpeta)?;
    let archivo = File::options().create(true).append(true).read(true).open(carpeta.join(nombre))?;
    match archivo.try_lock() {
        Ok(()) => Ok(Some(Cerrojo(archivo))),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

fn mandar(canal: &mut (impl Read + Write), rutas: &[PathBuf]) -> io::Result<()> {
    let rutas: Vec<_> = rutas.iter().map(|r| r.to_string_lossy()).collect();
    let mensaje = serde_json::to_vec(&rutas)?;
    canal.write_all(&(mensaje.len() as u32).to_le_bytes())?;
    canal.write_all(&mensaje)?;
    let mut respuesta = [0; 2];
    canal.read_exact(&mut respuesta)?;
    if &respuesta == RECIBIDO { Ok(()) } else { Err(io::ErrorKind::InvalidData.into()) }
}

fn recibir(canal: &mut (impl Read + Write)) -> io::Result<Vec<PathBuf>> {
    let mut largo = [0; 4];
    canal.read_exact(&mut largo)?;
    let largo = u32::from_le_bytes(largo);
    if largo > MAXIMO {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut mensaje = vec![0; largo as usize];
    canal.read_exact(&mut mensaje)?;
    let rutas: Vec<String> = serde_json::from_slice(&mensaje)?;
    canal.write_all(RECIBIDO)?;
    Ok(rutas.into_iter().map(PathBuf::from).collect())
}

/// Manda las rutas a la ventana abierta. Insiste un rato, porque puede estar terminando de arrancar.
pub fn enviar(carpeta: &Path, rutas: &[PathBuf], espera: Duration) -> bool {
    let limite = Instant::now() + espera;
    loop {
        if canal::conectar(carpeta).and_then(|mut c| mandar(&mut c, rutas)).is_ok() {
            return true;
        }
        if Instant::now() >= limite {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Desde ahora, lo que mande otro proceso llega a `entregar`, en otro hilo.
pub fn escuchar(carpeta: &Path, entregar: impl Fn(Vec<PathBuf>) + Send + Sync + 'static) -> io::Result<()> {
    canal::escuchar(carpeta, move |mut conexion| {
        if let Ok(rutas) = recibir(&mut conexion) {
            entregar(rutas);
        }
    })
}

#[cfg(windows)]
mod canal {
    use sha2::{Digest, Sha256};
    use std::ffi::OsString;
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::Path;
    use std::sync::Arc;
    use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_ANONYMOUS};
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
    use windows::core::{HSTRING, PWSTR};

    /// Cada usuario tiene su carpeta de datos, y por eso su propio canal.
    fn nombre(carpeta: &Path) -> String {
        let huella = Sha256::digest(carpeta.to_string_lossy().to_lowercase().as_bytes());
        let id: String = huella[..12].iter().map(|b| format!("{b:02x}")).collect();
        format!(r"\\.\pipe\eSign-ventana-{id}")
    }

    fn ejecutable(proceso: HANDLE) -> io::Result<OsString> {
        let mut ruta = vec![0u16; 32768];
        let mut largo = ruta.len() as u32;
        unsafe { QueryFullProcessImageNameW(proceso, PROCESS_NAME_WIN32, PWSTR(ruta.as_mut_ptr()), &mut largo) }?;
        Ok(OsString::from_wide(&ruta[..largo as usize]))
    }

    /// Antes de pasar o aceptar rutas, comparamos las rutas de los dos programas con la misma API.
    fn comprobar_programa(pid: u32) -> io::Result<()> {
        let proceso = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }?;
        let proceso = unsafe { OwnedHandle::from_raw_handle(proceso.0) };
        let otro = ejecutable(HANDLE(proceso.as_raw_handle()))?;
        let propio = ejecutable(unsafe { GetCurrentProcess() })?;
        if !propio.eq_ignore_ascii_case(&otro) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    #[test]
    fn solo_acepta_el_mismo_programa() {
        use std::process::{Command, Stdio};
        comprobar_programa(std::process::id()).unwrap();
        let mut otro = Command::new(std::env::var_os("ComSpec").unwrap())
            .args(["/D", "/Q"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let resultado = comprobar_programa(otro.id());
        drop(otro.stdin.take());
        otro.wait().unwrap();
        assert_eq!(resultado.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    }

    pub fn conectar(carpeta: &Path) -> io::Result<File> {
        let canal =
            File::options().read(true).write(true).security_qos_flags(SECURITY_ANONYMOUS.0).open(nombre(carpeta))?;
        let mut pid = 0;
        unsafe { GetNamedPipeServerProcessId(HANDLE(canal.as_raw_handle()), &mut pid) }?;
        comprobar_programa(pid)?;
        // Solo la ventana que recibe los archivos puede pasar al frente.
        _ = unsafe { AllowSetForegroundWindow(pid) };
        Ok(canal)
    }

    fn crear(nombre: &HSTRING, primero: bool) -> io::Result<File> {
        let modo = if primero { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX };
        let tipo = PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS;
        let canal = unsafe { CreateNamedPipeW(nombre, modo, tipo, PIPE_UNLIMITED_INSTANCES, 4096, 4096, 0, None) };
        if canal == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { File::from_raw_handle(canal.0) })
    }

    pub fn escuchar(carpeta: &Path, atender: impl Fn(File) + Send + Sync + 'static) -> io::Result<()> {
        let nombre = HSTRING::from(nombre(carpeta));
        let mut libre = crear(&nombre, true)?;
        let atender = Arc::new(atender);
        std::thread::spawn(move || {
            loop {
                let conectado = unsafe { ConnectNamedPipe(HANDLE(libre.as_raw_handle()), None) };
                let Ok(siguiente) = crear(&nombre, false) else { return };
                let conexion = std::mem::replace(&mut libre, siguiente);
                if conectado.is_ok() || conectado.is_err_and(|e| e.code() == ERROR_PIPE_CONNECTED.to_hresult()) {
                    let mut pid = 0;
                    if unsafe { GetNamedPipeClientProcessId(HANDLE(conexion.as_raw_handle()), &mut pid) }.is_err()
                        || comprobar_programa(pid).is_err()
                    {
                        continue;
                    }
                    let atender = atender.clone();
                    // En su hilo: una conexión que no manda nada no frena a las demás.
                    std::thread::spawn(move || {
                        let copia = conexion.try_clone();
                        atender(conexion);
                        // Cerrar un canal descarta lo que el otro lado no llegó a leer.
                        _ = copia.map(|c| c.sync_all());
                    });
                }
            }
        });
        Ok(())
    }
}

#[cfg(not(windows))]
mod canal {
    use std::io;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    fn ruta(carpeta: &Path) -> PathBuf {
        carpeta.join("ventana.sock")
    }

    /// Se comprueba la cuenta que abrió el otro extremo antes de intercambiar rutas.
    #[cfg(target_os = "macos")]
    fn comprobar_cuenta(canal: &UnixStream) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        let (mut usuario, mut grupo) = (0, 0);
        // El socket permanece abierto durante la consulta y los dos punteros son de salida.
        if unsafe { libc::getpeereid(canal.as_raw_fd(), &mut usuario, &mut grupo) } != 0 {
            return Err(io::Error::last_os_error());
        }
        if usuario != unsafe { libc::geteuid() } {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    pub fn conectar(carpeta: &Path) -> io::Result<UnixStream> {
        let canal = UnixStream::connect(ruta(carpeta))?;
        #[cfg(target_os = "macos")]
        comprobar_cuenta(&canal)?;
        canal.set_read_timeout(Some(Duration::from_secs(5)))?;
        canal.set_write_timeout(Some(Duration::from_secs(5)))?;
        Ok(canal)
    }

    pub fn escuchar(carpeta: &Path, atender: impl Fn(UnixStream) + Send + Sync + 'static) -> io::Result<()> {
        let ruta = ruta(carpeta);
        // Con el cerrojo tomado, un canal que quedó de antes es de un proceso que ya terminó.
        _ = std::fs::remove_file(&ruta);
        let oyente = UnixListener::bind(&ruta)?;
        std::fs::set_permissions(&ruta, std::fs::Permissions::from_mode(0o600))?;
        let atender = Arc::new(atender);
        std::thread::spawn(move || {
            for conexion in oyente.incoming().flatten() {
                #[cfg(target_os = "macos")]
                if comprobar_cuenta(&conexion).is_err() {
                    continue;
                }
                let atender = atender.clone();
                std::thread::spawn(move || {
                    _ = conexion.set_read_timeout(Some(Duration::from_secs(5)));
                    atender(conexion);
                });
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn una_sola_ventana_recibe_todo() {
        let carpeta = std::env::temp_dir().join(format!("esign-instancia-{}", std::process::id()));
        let cerrojo = tomar(&carpeta, "instancia.lock").unwrap().expect("libre");
        assert!(tomar(&carpeta, "instancia.lock").unwrap().is_none(), "lo tomaron dos");
        assert!(!enviar(&carpeta, &[], Duration::ZERO), "todavía no escucha nadie");
        let (aviso, llegada) = channel();
        escuchar(&carpeta, move |rutas| _ = aviso.send(rutas)).unwrap();
        // Una conexión que no manda nada no frena a las demás.
        let muda = canal::conectar(&carpeta).unwrap();
        let mandadas: Vec<_> = (0..20).map(|i| PathBuf::from(format!("/tmp/año {i}/«uno».pdf"))).collect();
        std::thread::scope(|s| {
            for ruta in &mandadas {
                s.spawn(|| assert!(enviar(&carpeta, std::slice::from_ref(ruta), Duration::from_secs(10))));
            }
        });
        let mut recibidas: Vec<PathBuf> =
            (0..20).flat_map(|_| llegada.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
        recibidas.sort();
        let mut esperadas = mandadas;
        esperadas.sort();
        assert_eq!(recibidas, esperadas);
        drop((muda, cerrojo));
        assert!(tomar(&carpeta, "instancia.lock").unwrap().is_some(), "no se soltó");
        _ = std::fs::remove_dir_all(carpeta);
    }
}

#![cfg_attr(windows, windows_subsystem = "windows")]

use esign::acerca::Acerca;
use esign::actualizar::{self, Canal, Modo};
use esign::{app, dialogos, idioma, instancia, tienda};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

fn main() -> ExitCode {
    #[cfg(windows)]
    let carpeta_segura = esign_motor::sistema::no_buscar_dll_en_la_carpeta_actual();
    let carpeta = tienda::carpeta_datos();
    idioma::iniciar(&carpeta);
    actualizar::al_arrancar();
    #[cfg(windows)]
    if let Err(e) = carpeta_segura {
        actualizar::registrar(&carpeta, &format!("Las DLL se siguen buscando en la carpeta actual: {e}"));
    }
    if let Some(codigo) = orden(&carpeta) {
        return codigo;
    }
    #[cfg(target_os = "macos")]
    if let Err(e) = esign_motor::sistema::preparar_perfil(&carpeta) {
        dialogos::avisar(&format!("No se pudo proteger la carpeta de datos de eSign. {e}"));
        return ExitCode::FAILURE;
    }
    let archivos: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        // El otro proceso puede estar en otra carpeta.
        .map(|r| std::path::absolute(&r).unwrap_or(r))
        .collect();
    // La versión portátil de Windows no se cruza con la instalada. En macOS hay una sola.
    let unica = cfg!(target_os = "macos") || instancia::instalada().is_some() || tienda::familia().is_some();
    let cerrojo = match unica.then(|| instancia::tomar(&carpeta, "instancia.lock")) {
        Some(Ok(None)) => return pasar(&carpeta, &archivos),
        Some(Ok(cerrojo)) => cerrojo,
        _ => None,
    };
    #[cfg(windows)]
    if let Some(ejecutable) = instancia::instalada() {
        // Si no se puede, eSign funciona igual: solo falta la opción del clic derecho.
        _ = esign::menu::asegurar(&ejecutable);
    }
    let canal = Canal::abrir(&carpeta);
    let automaticas = actualizar::automaticas(&carpeta);
    if let Some(canal) = canal.as_ref().filter(|_| automaticas) {
        // Con una versión ya descargada, este proceso termina acá y eSign vuelve a abrirse actualizado.
        canal.instalar(&archivos);
    }
    let acerca = Acerca::nueva(canal.clone(), automaticas);
    match app::ejecutar(carpeta, archivos, cerrojo.is_some(), acerca) {
        Ok(reiniciar) => {
            if let Some(canal) = canal.filter(|_| reiniciar) {
                canal.instalar(&[]);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            dialogos::avisar(&format!("eSign no pudo abrir su ventana. {e}"));
            ExitCode::FAILURE
        }
    }
}

/// Lo que usa GitHub Actions para probar el programa ya empaquetado. El resultado es el código de salida.
fn orden(carpeta: &std::path::Path) -> Option<ExitCode> {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    let modo = match argumentos.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--version"] => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            return Some(ExitCode::SUCCESS);
        }
        ["--verificar-canal", ruta] => {
            return Some(match actualizar::verificar_canal(ruta.as_ref()) {
                Ok(version) => {
                    println!("{version}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    actualizar::registrar(carpeta, &format!("No se pudo verificar el canal: {e}"));
                    ExitCode::FAILURE
                }
            });
        }
        ["--consultar-actualizaciones"] => Modo::Consultar,
        ["--comprobar-actualizaciones"] => Modo::Automatica,
        ["--descargar-actualizacion"] => Modo::Pedida,
        _ => return None,
    };
    let estado = Canal::abrir(carpeta).map_or(actualizar::Estado::SinCanal, |c| c.buscar(modo, |_| {}));
    Some(ExitCode::from(estado as u8))
}

/// Ya hay una ventana abierta: se le entregan los archivos y este proceso termina.
fn pasar(carpeta: &std::path::Path, archivos: &[PathBuf]) -> ExitCode {
    let espera = Duration::from_secs(if archivos.is_empty() { 5 } else { 30 });
    if instancia::enviar(carpeta, archivos, espera) {
        return ExitCode::SUCCESS;
    }
    dialogos::avisar(if archivos.is_empty() {
        "eSign ya está abierto."
    } else {
        "No se pudo pasar el PDF a la ventana de eSign que ya está abierta. Arrastralo a esa ventana."
    });
    ExitCode::FAILURE
}

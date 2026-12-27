#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    let archivos = std::env::args_os().skip(1).map(Into::into).collect();
    if let Err(e) = esign::app::ejecutar(archivos) {
        eprintln!("eSign no pudo abrir su ventana: {e}");
        std::process::exit(1);
    }
}

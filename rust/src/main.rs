//! Firma un PDF con la tarjeta desde la consola y mide cuánto tarda en abrir la versión actual.

#[cfg(windows)]
mod medir;

use esign_motor::aviso::{Diseno, Estilo, Formato};
use esign_motor::firmar::AvisoEnPagina;
use esign_motor::pagina::{Pagina, Recuadro};
use esign_motor::pdf::Pdf;
use esign_motor::pki::Cert;
use esign_motor::{R, RAIZ_NACIONAL, TSA_SINPE, falla, firmar, red, tarjeta};
use std::io::{Write, stdin, stdout};
use std::path::{Path, PathBuf};

const USO: &str = "Uso:
  esign-motor documento.pdf [salida.pdf]   Firma una copia con la tarjeta.
      --estilo roseta --formato estandar --pagina 1 --x 36 --y 36 --escala 1 --razon \"texto\" --invisible
  esign-motor medir [--corridas 11] [--exe ruta\\eSign.exe]   Mide la apertura de eSign.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Con doble clic o soltando un PDF, la consola se cerraría sin dejar leer el resultado.
    let esperar = args.is_empty() || (args.len() == 1 && args[0] != "medir");
    let resultado = if args.is_empty() { menu() } else { ejecutar(args) };
    if let Err(e) = &resultado {
        eprintln!("\nError: {e}");
    }
    if esperar && cfg!(windows) {
        _ = preguntar("\nEnter para cerrar.");
    }
    std::process::exit(resultado.is_err().into());
}

fn preguntar(texto: &str) -> String {
    print!("{texto} ");
    _ = stdout().flush();
    let mut linea = String::new();
    _ = stdin().read_line(&mut linea);
    linea.trim().trim_matches('"').to_string()
}

fn menu() -> R<()> {
    println!(
        "eSign en Rust, fase 1. Prototipo de prueba.\n\n  1. Firmar un PDF con la tarjeta\n  2. Medir cuánto tarda en abrir eSign\n"
    );
    match preguntar("Elegí 1 o 2:").as_str() {
        "1" => ejecutar(vec![preguntar("Arrastrá el PDF a esta ventana y presioná Enter:")]),
        "2" => ejecutar(vec!["medir".into()]),
        _ => Ok(()),
    }
}

fn ejecutar(args: Vec<String>) -> R<()> {
    let (mut modulo, mut tsa, mut raices, mut local) =
        (None, TSA_SINPE.to_string(), vec![Cert::leer(RAIZ_NACIONAL)?], false);
    let (mut libres, mut corridas, mut exe) = (Vec::new(), 11, None);
    let mut color = None;
    let mut p = Pedido {
        estilo: "roseta".into(),
        formato: "estandar".into(),
        pagina: 1,
        x: 36.0,
        y: 36.0,
        escala: 1.0,
        razon: None,
    };
    let mut visible = true;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut valor = || it.next().ok_or(USO);
        match a.as_str() {
            "--modulo" => modulo = Some(PathBuf::from(valor()?)),
            "--tsa" => tsa = valor()?,
            "--raiz" => raices.push(Cert::leer(&std::fs::read(valor()?)?)?),
            "--red-local" => local = true, // Solo para las pruebas con una autoridad propia.
            "--estilo" => p.estilo = valor()?,
            "--formato" => p.formato = valor()?,
            "--pagina" => p.pagina = valor()?.parse()?,
            "--x" => p.x = valor()?.parse()?,
            "--y" => p.y = valor()?.parse()?,
            "--escala" => p.escala = valor()?.parse()?,
            "--razon" => p.razon = Some(valor()?),
            "--invisible" => visible = false,
            "--corridas" => corridas = valor()?.parse()?,
            "--exe" => exe = Some(PathBuf::from(valor()?)),
            "--color" => color = Some(u32::from_str_radix(&valor()?, 16)?), // Para medir otro programa.
            _ if a.starts_with("--") => return falla(USO),
            _ => libres.push(a),
        }
    }
    match libres.first().map(String::as_str) {
        None => falla(USO),
        #[cfg(windows)]
        Some("medir") => medir::medir(exe, corridas, color),
        #[cfg(not(windows))]
        Some("medir") => falla(format!("La medición solo funciona en Windows ({exe:?}, {corridas}, {color:?}).")),
        Some(origen) => {
            let red = red::Red::nueva(local);
            let destino = libres.get(1).map(PathBuf::from);
            let o = firmar::Opciones { red: &red, raices: &raices, tsa: &tsa, razon: p.razon.as_deref(), aviso: None };
            firmar_archivo(Path::new(origen), destino, modulo, o, visible.then_some(&p))
        }
    }
}

/// Qué aviso poner y dónde, desde la esquina superior izquierda de la página.
struct Pedido {
    estilo: String,
    formato: String,
    pagina: usize,
    x: f64,
    y: f64,
    escala: f64,
    razon: Option<String>,
}

fn firmar_archivo(
    origen: &Path,
    destino: Option<PathBuf>,
    modulo: Option<PathBuf>,
    o: firmar::Opciones,
    pedido: Option<&Pedido>,
) -> R<()> {
    let original = std::fs::read(origen).map_err(|e| format!("No se pudo leer {}: {e}", origen.display()))?;
    let base = origen.file_stem().unwrap_or_default().to_string_lossy();
    let destino = destino.unwrap_or_else(|| {
        (1..)
            .map(|n| {
                origen.with_file_name(if n == 1 {
                    format!("{base}-firmado-rust.pdf")
                } else {
                    format!("{base}-firmado-rust-{n}.pdf")
                })
            })
            .find(|r| !r.exists())
            .expect("siempre hay un nombre libre")
    });
    if destino.exists() {
        return falla("El archivo de salida ya existe.");
    }
    println!("Buscando la tarjeta…");
    let tarjeta = tarjeta::Tarjeta::detectar(modulo)?;
    println!("Certificado: {}", tarjeta.certificado.comun());
    if let Some(aviso) = tarjeta.aviso_de_pin()? {
        println!("⚠ {aviso}");
    }
    let pin = match std::env::var("ESIGN_PIN_DE_PRUEBA") {
        Ok(pin) if o.raices.len() > 1 => pin, // Las pruebas usan un token de software con su propia raíz.
        _ => rpassword::prompt_password("PIN (no se ve al escribir): ")?,
    };
    if pin.is_empty() {
        return falla("El PIN está vacío. No se firmó nada.");
    }
    let formato = pedido.map_or(Some(Formato::Estandar), |p| Formato::de_nombre(&p.formato)).ok_or(USO)?;
    let estilo = pedido.map_or(Some(Estilo::Roseta), |p| Estilo::de_nombre(&p.estilo)).ok_or(USO)?;
    let diseno = Diseno { estilo, formato };
    let aviso = match pedido {
        Some(p) => {
            let pagina = p.pagina.checked_sub(1).ok_or("Las páginas se cuentan desde 1.")?;
            let medidas = Pagina::leer(&Pdf::abrir(original.clone())?, pagina)?.medidas();
            let recuadro = Recuadro::ubicar(formato, p.x, p.y, p.escala, medidas);
            Some(AvisoEnPagina { diseno: &diseno, pagina, recuadro, mostrar_razon: p.razon.is_some() })
        }
        None => None,
    };
    let o = firmar::Opciones { aviso, ..o };
    let mut etapas = firmar::Etapas::default();
    let firmado = firmar::firmar(original, &tarjeta, cryptoki::types::AuthPin::new(pin.into()), &o, &mut etapas)?;
    // Nunca pisa un archivo que haya aparecido mientras tanto.
    std::fs::OpenOptions::new().write(true).create_new(true).open(&destino)?.write_all(&firmado)?;
    println!("\nListo: {}\n", destino.display());
    for (nombre, ms) in &etapas.1 {
        println!("  {nombre:<24}{ms:>7.0} ms");
    }
    println!("  {:<24}{:>7.0} ms", "total sin escribir el PIN", etapas.1.iter().map(|e| e.1).sum::<f64>());
    Ok(())
}

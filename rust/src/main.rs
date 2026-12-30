//! Firma un PDF con la tarjeta desde la consola y mide cuánto tarda en abrir la versión actual.

#[cfg(windows)]
mod medir;

use esign_motor::aviso::{Estilo, Formato};
use esign_motor::firmar::AvisoEnPagina;
use esign_motor::office::{self, Tipo};
use esign_motor::pagina::{Pagina, Recuadro, Sitio};
use esign_motor::pdf::Pdf;
use esign_motor::persona::Persona;
use esign_motor::pki::Cert;
use esign_motor::sistema::{self, Copia};
use esign_motor::{R, RAIZ_NACIONAL, TSA_SINPE, ahora, falla, firmar, gaudi, red, tarjeta};
use std::io::{Write, stdin, stdout};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const USO: &str = "Uso:
  esign-motor documento.pdf [salida.pdf]   Firma una copia con la tarjeta.
      --estilo roseta --formato estandar --pagina 1 --x 36 --y 36 --escala 1 --razon \"texto\" --invisible
      --repetir 3,36,500[,escala[,formato]]   El mismo aviso también en otra página u otro lugar.
  esign-motor gaudi documento.pdf           Firma una copia con el teléfono. También .docx, .xlsx y .pptx.
      Los PDF aceptan las mismas opciones del aviso, y --sin-etiquetas.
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
        "eSign en Rust, fase 1. Prototipo de prueba.\n\n  1. Firmar un PDF con la tarjeta\n  \
         2. Firmar un PDF o un documento de Office con GAUDI\n  3. Medir cuánto tarda en abrir eSign\n"
    );
    let archivo = || preguntar("Arrastrá el archivo a esta ventana y presioná Enter:");
    match preguntar("Elegí 1, 2 o 3:").as_str() {
        "1" => ejecutar(vec![archivo()]),
        "2" => ejecutar(vec!["gaudi".into(), archivo()]),
        "3" => ejecutar(vec!["medir".into()]),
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
        repetir: Vec::new(),
    };
    let (mut visible, mut sin_etiquetas) = (true, false);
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
            "--repetir" => p.repetir.push(valor()?),
            "--invisible" => visible = false,
            "--sin-etiquetas" => sin_etiquetas = true,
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
        Some("gaudi") => {
            let origen = Path::new(libres.get(1).ok_or(USO)?);
            con_gaudi(origen, libres.get(2).map(PathBuf::from), &p, sin_etiquetas, &red::Red::nueva(local), &raices)
        }
        Some(origen) => {
            let red = red::Red::nueva(local);
            let destino = libres.get(1).map(PathBuf::from);
            // Por el entorno: en la orden la vería cualquier programa.
            let clave = std::env::var("ESIGN_CLAVE_PDF").ok();
            let (razon, clave) = (p.razon.as_deref(), clave.as_deref());
            let o = firmar::Opciones { red: &red, raices: &raices, tsa: &tsa, clave, razon, aviso: None, avance: None };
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
    repetir: Vec<String>,
}

impl Pedido {
    fn estilo(&self) -> R<Estilo> {
        Ok(Estilo::de_nombre(&self.estilo).ok_or(USO)?)
    }

    fn sitios(&self, pdf: &Pdf) -> R<Vec<Sitio>> {
        let sitio = |pagina: usize, x, y, escala, formato: &str| -> R<Sitio> {
            let formato = Formato::de_nombre(formato).ok_or(USO)?;
            let pagina = pagina.checked_sub(1).ok_or("Las páginas se cuentan desde 1.")?;
            let recuadro = Recuadro::ubicar(formato, x, y, escala, Pagina::leer(pdf, pagina)?.medidas());
            Ok(Sitio { pagina, recuadro, formato })
        };
        let mut sitios = vec![sitio(self.pagina, self.x, self.y, self.escala, &self.formato)?];
        for otro in &self.repetir {
            let partes: Vec<&str> = otro.split(',').collect();
            let [pagina, x, y, resto @ ..] = &partes[..] else { return falla(USO) };
            let escala = resto.first().map_or(Ok(self.escala), |e| e.parse())?;
            let formato = resto.get(1).copied().unwrap_or(&self.formato);
            sitios.push(sitio(pagina.parse()?, x.parse()?, y.parse()?, escala, formato)?);
        }
        Ok(sitios)
    }
}

/// `documento-firmado-rust.pdf`, o con un número si ese ya existe.
fn nombre_libre(origen: &Path) -> PathBuf {
    let base = origen.file_stem().unwrap_or_default().to_string_lossy();
    let extension = origen.extension().unwrap_or_default().to_string_lossy();
    (1..)
        .map(|n| if n == 1 { String::new() } else { format!("-{n}") })
        .map(|n| origen.with_file_name(format!("{base}-firmado-rust{n}.{extension}")))
        .find(|r| !r.exists())
        .expect("siempre hay un nombre libre")
}

/// La identidad que guardó eSign, o la que escriba la persona.
fn identidad() -> R<Persona> {
    let guardada = || -> Option<Persona> {
        let datos = std::fs::read(sistema::carpeta_datos().join("identidad.json")).ok()?;
        let v: serde_json::Value = serde_json::from_slice(&datos).ok()?;
        let campo = |clave: &str| v[clave].as_str().filter(|t| !t.trim().is_empty()).map(String::from);
        Some(Persona { nombre: campo("nombre")?, identificacion: campo("identificacion")?, tipo: campo("tipo")? })
    };
    if let Some(persona) = guardada() {
        return Ok(persona);
    }
    let persona = Persona {
        nombre: preguntar("Nombre completo, como está en el certificado:"),
        identificacion: preguntar("Número de cédula:"),
        tipo: "Cédula".into(),
    };
    if persona.nombre.is_empty() || persona.identificacion.is_empty() {
        return falla("Hacen falta el nombre y la cédula para comprobar quién firma.");
    }
    Ok(persona)
}

const ESPERA_DE_ESCRITURA: Duration = Duration::from_secs(3);
const ESPERA_DE_GAUDI: Duration = Duration::from_secs(10 * 60);

fn con_gaudi(
    origen: &Path,
    destino: Option<PathBuf>,
    p: &Pedido,
    sin_etiquetas: bool,
    red: &red::Red,
    raices: &[Cert],
) -> R<()> {
    let original = std::fs::read(origen).map_err(|e| format!("No se pudo leer {}: {e}", origen.display()))?;
    let extension = origen.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let office = Tipo::de_extension(&extension);
    if office.is_none() && extension != "pdf" {
        return falla("Elegí un archivo .pdf, .docx, .xlsx o .pptx.");
    }
    let destino = destino.unwrap_or_else(|| nombre_libre(origen));
    if destino.exists() {
        return falla("El archivo de salida ya existe.");
    }
    let persona = identidad()?;
    let base = sistema::carpeta_gaudi();
    sistema::limpiar_copias(&base);
    let inicio = Instant::now();
    let (preparado, copia) = if let Some(tipo) = office {
        office::revisar_documento(&original, tipo)?;
        let nombre = origen.file_name().unwrap_or_default().to_string_lossy().to_string();
        let copia = Copia::crear(&base.join("Office"), &original, Some(origen), |_| nombre)?;
        (original, copia)
    } else {
        let (pdf, estilo) = (Pdf::abrir(original.clone())?, p.estilo()?);
        let sitios = if firmar::tiene_firmas(&pdf) {
            println!("El PDF ya tiene firmas: va sin aviso visible, para no alterarlas.");
            Vec::new()
        } else {
            p.sitios(&pdf)?
        };
        let pedido =
            gaudi::Pedido { sitios: &sitios, estilo: &estilo, persona: &persona, sin_etiquetas, instante: ahora() };
        let preparado = gaudi::preparar(&original, &pedido)?;
        let copia = Copia::crear(&base, &preparado, Some(origen), |id| format!("para-gaudi-{id}.pdf"))?;
        (preparado, copia)
    };
    println!("Copia lista en {:.0} ms.", inicio.elapsed().as_secs_f64() * 1000.0);
    if sistema::iniciar_gaudi(&copia.archivo) {
        println!("GAUDI abierto en {:.0} ms. Aprobá la firma en el teléfono.", inicio.elapsed().as_secs_f64() * 1000.0);
    } else {
        println!("No se pudo abrir GAUDI solo. Firmá esta copia con el agente:\n  {}", copia.archivo.display());
    }

    let revisar = |firmado: &[u8]| -> R<Option<&str>> {
        if let Some(tipo) = office {
            return Ok(office::verificar(&preparado, firmado, tipo, &persona, red, raices)?.then_some(""));
        }
        Ok(match gaudi::verificar(&preparado, firmado, &persona, raices)? {
            gaudi::Respuesta::Pendiente(_) => None,
            gaudi::Respuesta::Firmada(f) if f.sello_del_documento => Some("La hora sale del sello del documento."),
            gaudi::Respuesta::Firmada(_) => Some("La hora sale del sello de la firma."),
        })
    };
    let limite = Instant::now() + ESPERA_DE_GAUDI;
    let mut rechazado: Option<(Vec<u8>, Instant)> = None;
    while Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(700));
        // GAUDI puede firmar la misma copia o dejar otra al lado.
        for ruta in std::fs::read_dir(copia.carpeta())?.flatten().map(|e| e.path()) {
            let misma = ruta.extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(&extension));
            if !misma {
                continue;
            }
            // Mientras GAUDI lo escribe puede estar bloqueado o a medias.
            let Ok(Some(firmado)) = sistema::leer_estable(&ruta) else { continue };
            if firmado.is_empty() || firmado == preparado {
                continue;
            }
            let revision = Instant::now();
            let detalle = match revisar(&firmado) {
                Ok(detalle) => detalle,
                // Puede estar a medio escribir: solo es un error si el archivo se queda así.
                Err(e) => match &rechazado {
                    Some((anterior, desde)) if *anterior == firmado => {
                        if desde.elapsed() > ESPERA_DE_ESCRITURA {
                            return Err(e);
                        }
                        continue;
                    }
                    _ => {
                        rechazado = Some((firmado, Instant::now()));
                        continue;
                    }
                },
            };
            if let Some(detalle) = detalle {
                println!("Firma comprobada en {:.0} ms. {detalle}", revision.elapsed().as_secs_f64() * 1000.0);
                copia.publicar(&firmado, &destino)?;
                copia.borrar();
                println!("Listo: {}", destino.display());
                return Ok(());
            }
        }
    }
    falla(format!("GAUDI no devolvió la firma en 10 minutos. La copia quedó en {}", copia.archivo.display()))
}

fn firmar_archivo(
    origen: &Path,
    destino: Option<PathBuf>,
    modulo: Option<PathBuf>,
    o: firmar::Opciones,
    pedido: Option<&Pedido>,
) -> R<()> {
    let original = std::fs::read(origen).map_err(|e| format!("No se pudo leer {}: {e}", origen.display()))?;
    let destino = destino.unwrap_or_else(|| nombre_libre(origen));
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
    let aviso = match pedido {
        Some(p) => Some((p.estilo()?, p.sitios(&Pdf::abrir_con(original.clone(), o.clave)?)?, p.razon.is_some())),
        None => None,
    };
    let aviso = aviso.as_ref().map(|(estilo, sitios, razon)| AvisoEnPagina { estilo, sitios, mostrar_razon: *razon });
    let o = firmar::Opciones { aviso, ..o };
    let mut etapas = firmar::Etapas::default();
    let firmado = firmar::firmar(original, &tarjeta, cryptoki::types::AuthPin::new(pin.into()), &o, &mut etapas)?;
    // Nunca pisa un archivo que haya aparecido mientras tanto.
    sistema::guardar_firmado(&firmado, &destino, origen)?;
    println!("\nListo: {}\n", destino.display());
    for (nombre, ms) in &etapas.1 {
        println!("  {nombre:<24}{ms:>7.0} ms");
    }
    println!("  {:<24}{:>7.0} ms", "total sin escribir el PIN", etapas.1.iter().map(|e| e.1).sum::<f64>());
    Ok(())
}

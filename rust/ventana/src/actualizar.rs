//! Actualizaciones de la versión instalada en Windows. El canal es el último release de GitHub: un manifiesto firmado con
//! Sigstore por el flujo que compila eSign en `main`, y el paquete que ese manifiesto anuncia. Sin una firma válida no se
//! descarga nada, y sin que el paquete coincida con lo firmado no se instala.

use crate::guardado;
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use esign_motor::R;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sigstore_trust_root::{SigstoreInstance, TrustedRoot};
use sigstore_verify::{VerificationPolicy, types::Bundle, verify};
use std::path::Path;

pub const MANIFIESTO: &str = "releases.win.json";
pub const FIRMA: &str = "releases.win.json.sigstore.json";
pub const PAQUETE: &str = "Reiterstahl.eSign";
const IDENTIDAD: &str = "https://github.com/reiterstahl/esign/.github/workflows/paquete-windows.yml@refs/heads/main";
const EMISOR: &str = "https://token.actions.githubusercontent.com";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Estado {
    AlDia = 0,
    Error = 1,
    /// Descargada y lista para instalar.
    Preparada = 2,
    /// La versión portátil no se actualiza sola.
    SinCanal = 3,
    /// Otro proceso ya está buscando.
    EnCurso = 4,
    Disponible = 5,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    /// Solo mira si hay una versión nueva.
    Consultar,
    /// Descarga si la persona dejó activadas las actualizaciones automáticas.
    Automatica,
    /// La persona pidió descargarla.
    Pedida,
}

pub fn automaticas(carpeta: &Path) -> bool {
    guardado::leer(&carpeta.join("actualizaciones.json"))["automaticas"] != false
}

pub fn guardar_automaticas(carpeta: &Path, si: bool) -> std::io::Result<()> {
    guardado::guardar(&carpeta.join("actualizaciones.json"), &json!({ "automaticas": si }))
}

fn version(texto: &str) -> R<[u32; 3]> {
    let partes: Vec<u32> = texto
        .split('.')
        .map(|p| if (1..=6).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()) { p.parse().ok() } else { None })
        .collect::<Option<_>>()
        .ok_or("El canal anunció una versión inválida.")?;
    Ok(partes.try_into().map_err(|_| "El canal anunció una versión inválida.")?)
}

pub fn es_mas_nueva(anunciada: &str, actual: &str) -> R<bool> {
    Ok(version(anunciada)? > version(actual)?)
}

/// Una versión anunciada por el canal, con la firma ya comprobada.
#[derive(Clone, Debug)]
pub struct Publicacion {
    pub version: String,
    pub nombre: String,
    pub sha256: String,
    pub tamano: u64,
    manifiesto: Vec<u8>,
    firma: Vec<u8>,
}

impl Publicacion {
    pub fn verificar(manifiesto: &[u8], firma: &[u8]) -> R<Self> {
        let sobre: Bundle = serde_json::from_slice(firma)?;
        let raiz = TrustedRoot::from_embedded(SigstoreInstance::PublicGood)?;
        verify(manifiesto, &sobre, &VerificationPolicy::new(IDENTIDAD, EMISOR), &raiz)?;
        Self::leer(manifiesto, firma)
    }

    fn leer(manifiesto: &[u8], firma: &[u8]) -> R<Self> {
        const MALO: &str = "El manifiesto no contiene un paquete completo válido de eSign.";
        let valor: Value = serde_json::from_slice(manifiesto)?;
        let Some([paquete]) = valor["Assets"].as_array().map(Vec::as_slice) else { return Err(MALO.into()) };
        let texto = |clave: &str| paquete[clave].as_str().unwrap_or_default();
        let anunciada = texto("Version").to_string();
        version(&anunciada)?;
        let nombre = format!("{PAQUETE}-{anunciada}-full.nupkg");
        let sha256 = texto("SHA256").to_ascii_lowercase();
        let tamano = paquete["Size"].as_u64().unwrap_or(0);
        let huella_valida = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
        if texto("PackageId") != PAQUETE
            || texto("FileName") != nombre
            || texto("Type") != "Full"
            || !huella_valida
            || tamano == 0
        {
            return Err(MALO.into());
        }
        Ok(Self { version: anunciada, nombre, sha256, tamano, manifiesto: manifiesto.into(), firma: firma.into() })
    }

    /// Guarda la prueba de lo que se descargó: se vuelve a comprobar entera antes de instalar.
    pub fn guardar(&self, carpeta: &Path) -> std::io::Result<()> {
        let valor = json!({ "manifiesto": BASE64.encode(&self.manifiesto), "firma": BASE64.encode(&self.firma) });
        guardado::guardar(&carpeta.join("actualizacion-verificada.json"), &valor)
    }

    pub fn recuperar(carpeta: &Path) -> R<Self> {
        let valor = guardado::leer(&carpeta.join("actualizacion-verificada.json"));
        let parte = |clave: &str| BASE64.decode(valor[clave].as_str().unwrap_or_default());
        Self::verificar(&parte("manifiesto")?, &parte("firma")?)
    }

    pub fn coincide(&self, archivo: &Path) -> bool {
        let Ok(mut entrada) = std::fs::File::open(archivo) else { return false };
        if entrada.metadata().map(|m| m.len()).ok() != Some(self.tamano) {
            return false;
        }
        let mut huella = Sha256::new();
        std::io::copy(&mut entrada, &mut huella).is_ok()
            && huella.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() == self.sha256
    }
}

/// Para el flujo que publica: comprueba con la aplicación ya empaquetada que el canal se puede verificar.
pub fn verificar_canal(carpeta: &Path) -> R<String> {
    let publicacion =
        Publicacion::verificar(&std::fs::read(carpeta.join(MANIFIESTO))?, &std::fs::read(carpeta.join(FIRMA))?)?;
    Ok(publicacion.version)
}

pub fn registrar(carpeta: &Path, mensaje: &str) {
    use std::io::Write;
    let ruta = carpeta.join("actualizaciones.log");
    // No crece sin fin en una máquina que nunca tiene conexión.
    let vaciar = std::fs::metadata(&ruta).is_ok_and(|m| m.len() > 256 * 1024);
    if let Ok(mut archivo) = std::fs::File::options().create(true).append(!vaciar).write(true).truncate(vaciar).open(ruta) {
        let segundos = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs());
        _ = writeln!(archivo, "{segundos} {mensaje}");
    }
}

pub use instalada::{Canal, al_arrancar};

/// En macOS eSign no se actualiza solo: mira el último release y, si trae el `.dmg`, ofrece su página.
#[cfg(any(target_os = "macos", test))]
fn hay_dmg_mas_nuevo(release: &[u8], actual: &str) -> R<bool> {
    let release: Value = serde_json::from_slice(release)?;
    let anunciada = release["tag_name"].as_str().and_then(|t| t.strip_prefix('v')).ok_or("El release no tiene versión.")?;
    let nueva = es_mas_nueva(anunciada, actual)?;
    let publicada = release["draft"] != true && release["prerelease"] != true;
    let con_dmg = release["assets"].as_array().is_some_and(|a| a.iter().any(|a| a["name"] == "eSign-macOS.dmg"));
    Ok(nueva && publicada && con_dmg)
}

/// Fuera de Windows eSign no se actualiza solo.
#[cfg(not(windows))]
mod instalada {
    use super::{Estado, Modo};
    use std::path::{Path, PathBuf};

    pub fn al_arrancar() {}

    /// Con un estado, el que muestra la compilación de pruebas sin consultar ni instalar nada.
    #[derive(Clone)]
    pub struct Canal(Option<Estado>);

    impl Canal {
        pub fn abrir(_: &Path) -> Option<Self> {
            let prueba = crate::mundo::actualizacion().map(|e| match e.as_str() {
                "disponible" => Estado::Disponible,
                "error" => Estado::Error,
                _ => Estado::AlDia,
            });
            (prueba.is_some() || cfg!(target_os = "macos")).then_some(Self(prueba))
        }

        pub fn buscar(&self, modo: Modo, avance: impl Fn(u8) + Send + 'static) -> Estado {
            let Some(estado) = self.0 else { return consultar() };
            if modo == Modo::Consultar || estado != Estado::Disponible || crate::mundo::en_mac() {
                return estado;
            }
            for p in (0..=100).step_by(20) {
                avance(p);
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
            Estado::Preparada
        }

        pub fn instalar(&self, _: &[PathBuf]) {}
    }

    #[cfg(not(target_os = "macos"))]
    fn consultar() -> Estado {
        Estado::SinCanal
    }

    #[cfg(target_os = "macos")]
    fn consultar() -> Estado {
        const ULTIMO: &str = "https://api.github.com/repos/reiterstahl/esign/releases/latest";
        let mirar = || -> super::R<bool> {
            let config = ureq::config::Config::builder()
                .https_only(true)
                .timeout_global(Some(std::time::Duration::from_secs(20)))
                .build();
            let pedido = ureq::Agent::new_with_config(config).get(ULTIMO);
            let mut r = pedido.header("Accept", "application/vnd.github+json").header("User-Agent", "eSign").call()?;
            super::hay_dmg_mas_nuevo(&r.body_mut().with_config().limit(1024 * 1024).read_to_vec()?, env!("CARGO_PKG_VERSION"))
        };
        match mirar() {
            Ok(true) => Estado::Disponible,
            Ok(false) => Estado::AlDia,
            Err(_) => Estado::Error,
        }
    }
}

/// Lo que depende de Velopack, que es quien instala.
#[cfg(windows)]
mod instalada {
    use super::*;
    use crate::{instancia, menu};
    use std::path::PathBuf;
    use std::sync::mpsc::channel;
    use std::time::Duration;
    use velopack::{HttpOptions, UpdateInfo, UpdateManager, VelopackApp, VelopackAsset, sources};

    const PUBLICO: &str = "https://github.com/reiterstahl/esign/releases/latest/download";
    const LIMITE: u64 = 256 * 1024;

    /// Lo primero que corre: Velopack abre eSign un momento al instalar, actualizar o quitar, para que registre o quite el
    /// clic derecho, y ese proceso termina acá.
    pub fn al_arrancar() {
        let registrar_menu = |_| {
            // Un fallo no impide instalar; al abrir eSign se intenta de nuevo.
            _ = instancia::instalada().map(|e| menu::asegurar(&e));
        };
        VelopackApp::build()
            .set_auto_apply_on_startup(false)
            .on_after_install_fast_callback(registrar_menu)
            .on_after_update_fast_callback(registrar_menu)
            .on_before_uninstall_fast_callback(|_| menu::eliminar())
            .run();
    }

    #[derive(Clone)]
    pub struct Canal {
        gestor: UpdateManager,
        datos: PathBuf,
        paquetes: PathBuf,
        #[cfg(feature = "pruebas")]
        prueba: Option<PathBuf>,
    }

    impl Canal {
        /// `None` en la versión portátil.
        pub fn abrir(datos: &Path) -> Option<Self> {
            let ejecutable = instancia::instalada()?;
            let raiz = ejecutable.parent()?.parent()?;
            let opciones = HttpOptions { TimeoutMilliseconds: 300_000, ..Default::default() };
            let fuente: Box<dyn sources::UpdateSource> =
                Box::new(sources::HttpSource::new_with_options(PUBLICO, opciones));
            // El canal local sin firma solo existe en el ejecutable de pruebas de Windows.
            #[cfg(feature = "pruebas")]
            let prueba = std::fs::read_to_string(ejecutable.with_file_name("canal-de-prueba.txt"))
                .ok()
                .map(|t| PathBuf::from(t.trim()))
                .filter(|r| r.is_dir());
            #[cfg(feature = "pruebas")]
            let fuente: Box<dyn sources::UpdateSource> = match &prueba {
                Some(ruta) => Box::new(sources::FileSource::new(ruta)),
                None => fuente,
            };
            let gestor = UpdateManager::new_boxed(fuente, None, None).ok()?;
            (!gestor.get_is_portable()).then(|| Self {
                gestor,
                datos: datos.into(),
                paquetes: raiz.join("packages"),
                #[cfg(feature = "pruebas")]
                prueba,
            })
        }

        pub fn version(&self) -> String {
            self.gestor.get_current_version_as_string()
        }

        fn consultar(&self) -> R<Option<Publicacion>> {
            let publicacion = self.publicacion()?;
            Ok(es_mas_nueva(&publicacion.version, &self.version())?.then_some(publicacion))
        }

        fn publicacion(&self) -> R<Publicacion> {
            #[cfg(feature = "pruebas")]
            if let Some(ruta) = &self.prueba {
                return Publicacion::leer(&std::fs::read(ruta.join(MANIFIESTO))?, b"");
            }
            let config =
                ureq::config::Config::builder().https_only(true).timeout_global(Some(Duration::from_secs(20))).build();
            let agente = ureq::Agent::new_with_config(config);
            let bajar = |nombre: &str| -> R<Vec<u8>> {
                let mut r = agente.get(format!("{PUBLICO}/{nombre}")).call()?;
                Ok(r.body_mut().with_config().limit(LIMITE).read_to_vec()?)
            };
            Publicacion::verificar(&bajar(MANIFIESTO)?, &bajar(FIRMA)?)
        }

        /// La versión descargada que falta instalar. Lo que haya en la carpeta no alcanza: tiene que ser lo que se firmó.
        fn pendiente(&self) -> Option<VelopackAsset> {
            let pendiente = self.gestor.get_update_pending_restart()?;
            let publicacion = Publicacion::recuperar(&self.datos);
            #[cfg(feature = "pruebas")]
            let publicacion = if self.prueba.is_some() { self.publicacion() } else { publicacion };
            let p = publicacion.ok()?;
            (pendiente.PackageId == PAQUETE
                && pendiente.Version == p.version
                && pendiente.FileName == p.nombre
                && es_mas_nueva(&p.version, &self.version()).ok()?
                && p.coincide(&self.paquetes.join(&p.nombre)))
            .then(|| activo(&p))
        }

        pub fn buscar(&self, modo: Modo, avance: impl Fn(u8) + Send + 'static) -> Estado {
            self.intentar(modo, avance).unwrap_or_else(|e| {
                registrar(&self.datos, &format!("No se pudo actualizar: {e}"));
                Estado::Error
            })
        }

        fn intentar(&self, modo: Modo, avance: impl Fn(u8) + Send + 'static) -> R<Estado> {
            if modo == Modo::Consultar {
                // Una versión ya descargada se ofrece aunque las automáticas estén desactivadas.
                let lista = self.pendiente().is_some();
                return Ok(match lista {
                    true => Estado::Preparada,
                    false if self.consultar()?.is_some() => Estado::Disponible,
                    false => Estado::AlDia,
                });
            }
            let Some(_cerrojo) = instancia::tomar(&self.datos, "actualizacion.lock")? else { return Ok(Estado::EnCurso) };
            let descargar = || modo == Modo::Pedida || automaticas(&self.datos);
            if descargar() && self.pendiente().is_some() {
                return Ok(Estado::Preparada);
            }
            let Some(p) = self.consultar()? else { return Ok(Estado::AlDia) };
            if !descargar() {
                return Ok(Estado::Disponible);
            }
            let paquete = self.paquetes.join(&p.nombre);
            // Velopack da por bueno un paquete con ese nombre sin volver a mirarlo.
            if paquete.exists() && !p.coincide(&paquete) {
                std::fs::remove_file(&paquete)?;
            }
            avance(0);
            let (aviso, llegada) = channel::<i16>();
            std::thread::spawn(move || llegada.into_iter().for_each(|p| avance(p.clamp(0, 100) as u8)));
            let destino = UpdateInfo { TargetFullRelease: activo(&p), ..Default::default() };
            self.gestor.download_updates(&destino, Some(aviso))?;
            if !p.coincide(&paquete) {
                return Err("El paquete descargado difiere del manifiesto firmado.".into());
            }
            p.guardar(&self.datos)?;
            Ok(Estado::Preparada)
        }

        /// Si hay una versión descargada, termina este proceso, la instala y vuelve a abrir eSign con los mismos archivos.
        pub fn instalar(&self, archivos: &[PathBuf]) {
            let Ok(Some(_cerrojo)) = instancia::tomar(&self.datos, "actualizacion.lock") else { return };
            let Some(pendiente) = self.pendiente() else { return };
            if let Err(e) = self.gestor.apply_updates_and_restart_with_args(&pendiente, archivos) {
                registrar(&self.datos, &format!("No se pudo instalar la actualización: {e}"));
            }
        }
    }

    fn activo(p: &Publicacion) -> VelopackAsset {
        VelopackAsset {
            PackageId: PAQUETE.into(),
            Version: p.version.clone(),
            Type: "Full".into(),
            FileName: p.nombre.clone(),
            SHA256: p.sha256.clone(),
            Size: p.tamano,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    // El manifiesto real de la 1.3.8, con su firma.
    const M: &[u8] = include_bytes!("../../pruebas/canal/releases.win.json");
    const F: &[u8] = include_bytes!("../../pruebas/canal/releases.win.json.sigstore.json");

    #[test]
    fn avisa_en_macos_solo_si_hay_dmg() {
        let release = |cambio: &str| {
            let base = r#"{"tag_name":"v2.1.0","draft":false,"prerelease":false,"assets":[{"name":"eSign-macOS.dmg"}]}"#;
            let (antes, despues) = cambio.split_once("=>").unwrap_or(("", ""));
            hay_dmg_mas_nuevo(base.replacen(antes, despues, 1).as_bytes(), "2.0.1")
        };
        assert!(release("").unwrap());
        for no in ["v2.1.0=>v2.0.1", "v2.1.0=>v1.9.9", "\"prerelease\":false=>\"prerelease\":true", "eSign-macOS.dmg=>otro.zip"] {
            assert!(!release(no).unwrap(), "{no}");
        }
        assert!(release("v2.1.0=>nueva").is_err());
    }

    #[test]
    fn acepta_el_canal_publicado() {
        let p = Publicacion::verificar(M, F).unwrap();
        assert_eq!((p.version.as_str(), p.tamano), ("1.3.8", 53279906));
        assert_eq!(p.nombre, "Reiterstahl.eSign-1.3.8-full.nupkg");
    }

    #[test]
    fn rechaza_lo_que_no_se_firmo() {
        let cambiado = String::from_utf8(M.into()).unwrap().replace("1.3.8", "9.9.9");
        assert!(Publicacion::leer(cambiado.as_bytes(), F).is_ok(), "el contenido por sí solo es válido");
        assert!(Publicacion::verificar(cambiado.as_bytes(), F).is_err());
        assert!(Publicacion::verificar(M, b"{}").is_err());
        let mut firma: Value = serde_json::from_slice(F).unwrap();
        firma["verificationMaterial"]["tlogEntries"] = json!([]);
        assert!(Publicacion::verificar(M, firma.to_string().as_bytes()).is_err(), "sin registro público");
    }

    #[test]
    fn rechaza_un_firmante_que_no_es_el_de_esign() {
        let sobre: Bundle = serde_json::from_slice(F).unwrap();
        let raiz = TrustedRoot::from_embedded(SigstoreInstance::PublicGood).unwrap();
        let probar = |identidad: &str, emisor: &str| verify(M, &sobre, &VerificationPolicy::new(identidad, emisor), &raiz);
        assert!(probar(IDENTIDAD, EMISOR).is_ok());
        assert!(probar(&IDENTIDAD.replace("/main", "/otra"), EMISOR).is_err());
        assert!(probar(&IDENTIDAD.replace("reiterstahl", "otro"), EMISOR).is_err());
        assert!(probar(IDENTIDAD, "https://accounts.google.com").is_err());
    }

    #[test]
    fn rechaza_un_manifiesto_raro() {
        let con = |clave: &str, valor: Value| {
            let mut m: Value = serde_json::from_slice(M).unwrap();
            m["Assets"][0][clave] = valor;
            Publicacion::leer(m.to_string().as_bytes(), b"")
        };
        assert!(con("Version", json!("1.3.8")).is_ok());
        for (clave, valor) in [
            ("Version", json!("1.3")),
            ("Version", json!("1.3.8-beta")),
            ("Version", json!("+1.3.8")),
            ("FileName", json!("../otro.nupkg")),
            ("PackageId", json!("Otro")),
            ("Type", json!("Delta")),
            ("SHA256", json!("")),
            ("Size", json!(0)),
        ] {
            assert!(con(clave, valor.clone()).is_err(), "{clave} = {valor}");
        }
        let dos = json!({"Assets": [serde_json::from_slice::<Value>(M).unwrap()["Assets"][0], {}]});
        assert!(Publicacion::leer(dos.to_string().as_bytes(), b"").is_err());
    }

    #[test]
    fn compara_versiones_como_numeros() {
        assert!(es_mas_nueva("1.10.0", "1.9.9").unwrap() && es_mas_nueva("2.0.0", "1.3.8").unwrap());
        assert!(!es_mas_nueva("1.3.8", "1.3.8").unwrap() && !es_mas_nueva("1.3.8", "2.0.0").unwrap());
    }

    #[test]
    fn lo_descargado_se_vuelve_a_comprobar() {
        let carpeta = std::env::temp_dir().join(format!("esign-actualizar-{}", std::process::id()));
        assert!(Publicacion::recuperar(&carpeta).is_err());
        assert!(automaticas(&carpeta), "activadas mientras no se diga otra cosa");
        guardar_automaticas(&carpeta, false).unwrap();
        assert!(!automaticas(&carpeta));
        let mut p = Publicacion::verificar(M, F).unwrap();
        p.guardar(&carpeta).unwrap();
        assert_eq!(Publicacion::recuperar(&carpeta).unwrap().sha256, p.sha256);
        let archivo = carpeta.join("paquete");
        std::fs::write(&archivo, b"hola").unwrap();
        assert!(!p.coincide(&archivo));
        p.tamano = 4;
        assert!(!p.coincide(&archivo), "mismo tamaño, otro contenido");
        p.sha256 = "b221d9dbb083a7f33428d7c2a3c3198ae925614d70210e28716ccaa7cd4ddb79".into();
        assert!(p.coincide(&archivo));
        std::fs::remove_dir_all(carpeta).unwrap();
    }
}

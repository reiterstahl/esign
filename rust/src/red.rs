//! Consultas HTTP de certificados. Solo salen a direcciones públicas, también tras una redirección.

use crate::{R, falla};
use std::net::IpAddr;
use std::time::Duration;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

const LIMITE: u64 = 20 * 1024 * 1024;

#[derive(Debug)]
struct SoloPublicas(DefaultResolver);

pub fn es_publica(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_multicast()
                || ip.is_documentation()
                || a == 0
                || a >= 240
                || (a == 100 && b & 0xc0 == 64)
                || (a == 198 && b & 0xfe == 18)
                || (a == 192 && b == 0 && c == 0))
        }
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(v4) => es_publica(v4.into()),
            // Solo 2000::/3 es enrutable, y 2002::/16 y 2001::/23 pueden envolver una dirección privada.
            None => {
                let s = ip.segments();
                s[0] & 0xe000 == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8))
            }
        },
    }
}

impl Resolver for SoloPublicas {
    fn resolve(&self, uri: &Uri, config: &Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let todas = self.0.resolve(uri, config, timeout)?;
        // Se rechaza el nombre entero: una respuesta que mezcla públicas y privadas no es de fiar.
        if todas.iter().any(|d| !es_publica(d.ip())) {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(todas)
    }
}

pub struct Red(ureq::Agent);

impl Red {
    pub fn nueva(permitir_local: bool) -> Self {
        let config =
            Config::builder().timeout_global(Some(Duration::from_secs(15))).max_redirects(3).proxy(None).build();
        Self(if permitir_local {
            ureq::Agent::new_with_config(config)
        } else {
            ureq::Agent::with_parts(config, DefaultConnector::default(), SoloPublicas(DefaultResolver::default()))
        })
    }

    pub fn bajar(&self, url: &str) -> R<Vec<u8>> {
        let mut r = self.0.get(codificar(url)?).call().map_err(|e| format!("No se pudo bajar {url}: {e}"))?;
        Ok(r.body_mut().with_config().limit(LIMITE).read_to_vec()?)
    }

    pub fn enviar(&self, url: &str, tipo: &str, datos: &[u8]) -> R<Vec<u8>> {
        let mut r = self
            .0
            .post(codificar(url)?)
            .header("Content-Type", tipo)
            .send(datos)
            .map_err(|e| format!("Sin respuesta de {url}: {e}"))?;
        Ok(r.body_mut().with_config().limit(LIMITE).read_to_vec()?)
    }
}

/// Las direcciones de los certificados del BCCR traen espacios sin codificar.
fn codificar(url: &str) -> R<String> {
    if !url.starts_with("http://") {
        return falla(format!("Solo se admiten consultas http: {url}"));
    }
    Ok(url.bytes().map(|b| if b.is_ascii_graphic() { (b as char).to_string() } else { format!("%{b:02X}") }).collect())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_direcciones_publicas() {
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.100.1.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:10.0.0.1",
            "224.0.0.1",
            "2002:7f00:1::",
            "198.18.0.1",
            "255.255.255.255",
        ] {
            assert!(!es_publica(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "201.194.0.1", "2606:4700::1111"] {
            assert!(es_publica(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn codifica_los_espacios() {
        assert_eq!(codificar("http://a.cr/CA RAIZ.crl").unwrap(), "http://a.cr/CA%20RAIZ.crl");
        assert!(codificar("file:///etc/passwd").is_err());
    }
}

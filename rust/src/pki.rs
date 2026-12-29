//! Certificados: cadena hasta una raíz conocida y prueba de que nadie los revocó.

use crate::red::Red;
use crate::{R, ahora, falla};
use const_oid::ObjectIdentifier;
use const_oid::db::{rfc5280, rfc5912, rfc6960};
use der::asn1::OctetString;
use der::{Any, Decode, Encode, Tag, Tagged};
use rsa::pkcs8::DecodePublicKey;
use rsa::signature::Verifier;
use rsa::{PublicKey, pkcs1v15};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use spki::AlgorithmIdentifierOwned;
use std::collections::BTreeSet;
use x509_cert::Certificate;
use x509_cert::crl::CertificateList;
use x509_cert::ext::Extensions;
use x509_cert::ext::pkix::name::{DistributionPointName, GeneralName};
use x509_cert::ext::pkix::{
    AuthorityInfoAccessSyntax, BasicConstraints, CrlDistributionPoints, ExtendedKeyUsage, KeyUsage,
};
use x509_cert::name::Name;
use x509_ocsp::{
    BasicOcspResponse, CertId, CertStatus, OcspRequest, OcspResponse, OcspResponseStatus, Request, TbsRequest,
};

/// Diferencia de reloj que se perdona, en segundos.
const TOLERANCIA: u64 = 300;
const OCSP_SIN_REVISION: ObjectIdentifier = rfc6960::ID_PKIX_OCSP_NOCHECK;

#[derive(Clone)]
pub struct Cert {
    pub der: Vec<u8>,
    pub c: Certificate,
}

impl Cert {
    pub fn leer(datos: &[u8]) -> R<Self> {
        let der = if datos.starts_with(b"-----") {
            der::Document::from_pem(std::str::from_utf8(datos)?).map_err(|e| e.to_string())?.1.as_bytes().to_vec()
        } else {
            datos.to_vec()
        };
        Ok(Self { c: Certificate::from_der(&der)?, der })
    }

    pub fn comun(&self) -> String {
        self.atributo(const_oid::db::rfc4519::CN).unwrap_or_else(|| self.c.tbs_certificate.subject.to_string())
    }

    /// El nombre de la autoridad que lo emitió.
    pub fn emisor(&self) -> Option<String> {
        atributo(&self.c.tbs_certificate.issuer, const_oid::db::rfc4519::CN)
    }

    pub fn atributo(&self, oid: ObjectIdentifier) -> Option<String> {
        atributo(&self.c.tbs_certificate.subject, oid)
    }

    pub fn usos(&self) -> Option<KeyUsage> {
        self.c.tbs_certificate.get::<KeyUsage>().ok().flatten().map(|(_, u)| u)
    }

    fn uso_extendido(&self, oid: ObjectIdentifier) -> bool {
        matches!(self.c.tbs_certificate.get::<ExtendedKeyUsage>(), Ok(Some((_, e))) if e.0.contains(&oid))
    }

    pub fn clave(&self) -> R<PublicKey> {
        let spki = self.c.tbs_certificate.subject_public_key_info.to_der()?;
        Ok(PublicKey::from_public_key_der(&spki).map_err(|_| "El certificado no usa una clave RSA.")?)
    }

    fn vigente(&self, t: u64) -> R<()> {
        let v = &self.c.tbs_certificate.validity;
        if t + TOLERANCIA < v.not_before.to_unix_duration().as_secs() || t > v.not_after.to_unix_duration().as_secs() {
            return falla(format!("El certificado «{}» está fuera de su período de validez.", self.comun()));
        }
        Ok(())
    }

    fn accesos(&self, metodo: ObjectIdentifier) -> Vec<String> {
        let Ok(Some((_, lista))) = self.c.tbs_certificate.get::<AuthorityInfoAccessSyntax>() else { return Vec::new() };
        lista.0.iter().filter(|a| a.access_method == metodo).filter_map(|a| direccion(&a.access_location)).collect()
    }

    fn listas(&self) -> Vec<String> {
        let Ok(Some((_, puntos))) = self.c.tbs_certificate.get::<CrlDistributionPoints>() else { return Vec::new() };
        let mut v = Vec::new();
        for p in &puntos.0 {
            if let Some(DistributionPointName::FullName(nombres)) = &p.distribution_point {
                v.extend(nombres.iter().filter_map(direccion));
            }
        }
        v.dedup();
        v
    }

    /// Comprueba que `emisor` firmó este certificado y que tenía permiso para hacerlo.
    fn emitido_por(&self, emisor: &Cert) -> bool {
        let Ok(Some((_, basicas))) = emisor.c.tbs_certificate.get::<BasicConstraints>() else { return false };
        self.c.tbs_certificate.issuer == emisor.c.tbs_certificate.subject
            && basicas.ca
            && emisor.usos().is_none_or(|u| u.key_cert_sign())
            && firmado_por(&self.der, &self.c.signature_algorithm, self.c.signature.raw_bytes(), emisor).is_ok()
    }
}

fn atributo(nombre: &Name, oid: ObjectIdentifier) -> Option<String> {
    let valor = nombre.0.iter().flat_map(|rdn| rdn.0.iter()).find(|a| a.oid == oid)?;
    let datos = valor.value.value();
    if valor.value.tag() == Tag::BmpString {
        let letras: Vec<u16> = datos.as_chunks().0.iter().map(|p| u16::from_be_bytes(*p)).collect();
        return String::from_utf16(&letras).ok();
    }
    // Los certificados viejos usan Latin-1 donde dicen TeletexString.
    Some(String::from_utf8(datos.to_vec()).unwrap_or_else(|_| datos.iter().map(|b| char::from(*b)).collect()))
}

fn direccion(nombre: &GeneralName) -> Option<String> {
    match nombre {
        GeneralName::UniformResourceIdentifier(u) if u.as_str().starts_with("http://") => Some(u.to_string()),
        _ => None,
    }
}

/// Los bytes del primer elemento de una SEQUENCE, tal como vinieron: es lo que está firmado.
fn primer_elemento(der: &[u8]) -> R<&[u8]> {
    let (encabezado, _) = largo(der)?;
    let dentro = der.get(encabezado..).ok_or("DER cortado")?;
    let (e, l) = largo(dentro)?;
    Ok(dentro.get(..e.checked_add(l).ok_or("DER cortado")?).ok_or("DER cortado")?)
}

/// Largo del encabezado y del contenido de un elemento DER.
pub fn largo(der: &[u8]) -> R<(usize, usize)> {
    let primero = usize::from(*der.get(1).ok_or("DER cortado")?);
    if primero < 0x80 {
        return Ok((2, primero));
    }
    let n = primero & 0x7f;
    if n == 0 || n > 4 {
        return falla("DER con un largo que no se admite");
    }
    let l = der.get(2..2 + n).ok_or("DER cortado")?.iter().fold(0usize, |a, b| a << 8 | usize::from(*b));
    Ok((2 + n, l))
}

fn firmado_por(der: &[u8], algoritmo: &AlgorithmIdentifierOwned, firma: &[u8], emisor: &Cert) -> R<()> {
    verificar(&emisor.clave()?, algoritmo.oid, None, primer_elemento(der)?, firma)
}

/// RSA PKCS#1 v1.5 con SHA-2. SHA-1 no se acepta. `resumen` hace falta cuando el algoritmo dice solo «RSA».
pub fn verificar(
    clave: &PublicKey,
    algoritmo: ObjectIdentifier,
    resumen: Option<ObjectIdentifier>,
    datos: &[u8],
    firma: &[u8],
) -> R<()> {
    // `rsa` pide su propia versión de `sha2`, más nueva que la que admiten las bibliotecas de certificados.
    use rsa::sha2::{Sha256, Sha384, Sha512};
    let firma = pkcs1v15::Signature::try_from(firma).map_err(|e| e.to_string())?;
    let clave = clave.clone();
    let resumen = if algoritmo == rfc5912::RSA_ENCRYPTION { resumen } else { None };
    let ok = match (algoritmo, resumen) {
        (rfc5912::SHA_256_WITH_RSA_ENCRYPTION, _) | (_, Some(rfc5912::ID_SHA_256)) => {
            pkcs1v15::VerifyingKey::<Sha256>::new(clave).verify(datos, &firma)
        }
        (rfc5912::SHA_384_WITH_RSA_ENCRYPTION, _) | (_, Some(rfc5912::ID_SHA_384)) => {
            pkcs1v15::VerifyingKey::<Sha384>::new(clave).verify(datos, &firma)
        }
        (rfc5912::SHA_512_WITH_RSA_ENCRYPTION, _) | (_, Some(rfc5912::ID_SHA_512)) => {
            pkcs1v15::VerifyingKey::<Sha512>::new(clave).verify(datos, &firma)
        }
        _ => return falla(format!("Algoritmo de firma no admitido: {algoritmo}")),
    };
    Ok(ok.map_err(|_| "La firma no coincide con el certificado.")?)
}

/// Lo que se guarda en el PDF para poder comprobar la firma dentro de unos años.
#[derive(Default)]
pub struct Evidencia {
    pub certificados: BTreeSet<Vec<u8>>,
    pub ocsp: BTreeSet<Vec<u8>>,
    pub crl: BTreeSet<Vec<u8>>,
}

/// De dónde salen las pruebas de que un certificado no está revocado.
#[derive(Clone, Copy)]
enum Fuente<'a> {
    /// De las autoridades, al firmar.
    Red(&'a Red),
    /// De lo que ya trae el documento, y para el instante que certifica su sello de tiempo.
    Documento(&'a Evidencia, u64),
}

pub struct Validador<'a> {
    fuente: Fuente<'a>,
    raices: &'a [Cert],
    pub conocidos: Vec<Cert>,
    pub evidencia: Evidencia,
}

impl<'a> Validador<'a> {
    pub fn en_linea(red: &'a Red, raices: &'a [Cert]) -> Self {
        Self { fuente: Fuente::Red(red), raices, conocidos: Vec::new(), evidencia: Evidencia::default() }
    }

    /// Sin red: todo tiene que estar en `trae`, que son los datos de validación del documento.
    pub fn del_documento(trae: &'a Evidencia, hora: u64, raices: &'a [Cert]) -> Self {
        let conocidos = trae.certificados.iter().filter_map(|c| Cert::leer(c).ok()).collect();
        Self { fuente: Fuente::Documento(trae, hora), raices, conocidos, evidencia: Evidencia::default() }
    }

    fn hora(&self) -> u64 {
        match self.fuente {
            Fuente::Red(_) => ahora(),
            Fuente::Documento(_, hora) => hora,
        }
    }

    /// La cadena desde `hoja` hasta la raíz, comprobada y con la revocación de cada eslabón guardada como evidencia.
    pub fn validar(&mut self, hoja: &Cert) -> R<Vec<Cert>> {
        let mut cadena = vec![hoja.clone()];
        while !self.raices.iter().any(|r| r.der == cadena[cadena.len() - 1].der) {
            let ultimo = &cadena[cadena.len() - 1].c.tbs_certificate;
            if ultimo.issuer == ultimo.subject {
                return falla(format!("«{}» no es de confianza.", cadena[cadena.len() - 1].comun()));
            }
            if cadena.len() > 6 {
                return falla("La cadena de certificados es demasiado larga.");
            }
            let emisor = self.emisor(&cadena[cadena.len() - 1])?;
            cadena.push(emisor);
        }
        for (i, c) in cadena.iter().enumerate() {
            c.vigente(self.hora())?;
            self.evidencia.certificados.insert(c.der.clone());
            // `i` autoridades intermedias quedan por debajo de esta, sin contar la hoja.
            if i > 0
                && let Ok(Some((_, b))) = c.c.tbs_certificate.get::<BasicConstraints>()
                && b.path_len_constraint.is_some_and(|max| usize::from(max) < i - 1)
            {
                return falla(format!("«{}» no puede tener tantas autoridades debajo.", c.comun()));
            }
        }
        for par in cadena.windows(2) {
            self.revocacion(&par[0], &par[1])?;
        }
        Ok(cadena)
    }

    fn en_fecha(&self, desde: u64, hasta: Option<u64>) -> R<()> {
        if desde > ahora() + TOLERANCIA {
            return falla("La respuesta de revocación tiene fecha futura. Revisá el reloj del equipo.");
        }
        // Sin fecha de vencimiento se acepta solo si es reciente.
        if hasta.unwrap_or(desde + 24 * 3600) + TOLERANCIA < self.hora() {
            return falla("La respuesta de revocación está vencida.");
        }
        Ok(())
    }

    fn emisor(&mut self, c: &Cert) -> R<Cert> {
        if let Some(e) = self.raices.iter().chain(&self.conocidos).find(|e| c.emitido_por(e)) {
            return Ok(e.clone());
        }
        let Fuente::Red(red) = self.fuente else {
            return falla(format!("El documento no trae el certificado de quien emitió «{}».", c.comun()));
        };
        for url in c.accesos(rfc5280::ID_AD_CA_ISSUERS) {
            if let Ok(e) = red.bajar(&url).and_then(|d| Cert::leer(&d))
                && c.emitido_por(&e)
            {
                self.conocidos.push(e.clone());
                return Ok(e);
            }
        }
        falla(format!("No se encontró quién emitió el certificado «{}».", c.comun()))
    }

    fn revocacion(&mut self, c: &Cert, emisor: &Cert) -> R<()> {
        let mut motivos = Vec::new();
        match self.fuente {
            Fuente::Red(red) => {
                for url in c.accesos(rfc5280::ID_AD_OCSP) {
                    let consulta = pedido_ocsp(c, emisor)?;
                    let respuesta = red.enviar(&url, "application/ocsp-request", &consulta);
                    match respuesta.and_then(|datos| self.ocsp(&datos, c, emisor)) {
                        Ok(()) => return Ok(()),
                        Err(e) if revocado(&*e) => return Err(e),
                        Err(e) => motivos.push(e.to_string()),
                    }
                }
                self.por_lista(c, emisor, motivos)
            }
            Fuente::Documento(trae, _) => {
                // Se revisan todas: si alguna dice que está revocado, no importa lo que digan las demás.
                let mut vigente = false;
                for datos in &trae.ocsp {
                    match self.ocsp(datos, c, emisor) {
                        Ok(()) => vigente = true,
                        Err(e) if revocado(&*e) => return Err(e),
                        Err(_) => {}
                    }
                }
                match self.por_lista(c, emisor, motivos) {
                    Err(e) if revocado(&*e) || !vigente => Err(e),
                    _ => Ok(()),
                }
            }
        }
    }

    fn por_lista(&mut self, c: &Cert, emisor: &Cert, mut motivos: Vec<String>) -> R<()> {
        match self.fuente {
            Fuente::Red(red) => {
                for url in c.listas() {
                    match red.bajar(&url).and_then(|datos| self.crl(&datos, c, emisor)) {
                        Ok(()) => return Ok(()),
                        Err(e) if revocado(&*e) => return Err(e),
                        Err(e) => motivos.push(e.to_string()),
                    }
                }
            }
            Fuente::Documento(trae, _) => {
                let mut vigente = false;
                for datos in &trae.crl {
                    match self.crl(datos, c, emisor) {
                        Ok(()) => vigente = true,
                        Err(e) if revocado(&*e) => return Err(e),
                        Err(_) => {}
                    }
                }
                if vigente {
                    return Ok(());
                }
                motivos.push("El documento no trae datos de revocación que sirvan.".into());
            }
        }
        falla(format!("No se pudo confirmar que «{}» siga vigente. {}", c.comun(), motivos.join(" ")))
    }

    fn crl(&mut self, datos: &[u8], c: &Cert, emisor: &Cert) -> R<()> {
        let lista = CertificateList::from_der(datos)?;
        let l = &lista.tbs_cert_list;
        if l.issuer != c.c.tbs_certificate.issuer {
            return falla("La lista de revocación es de otra autoridad.");
        }
        firmado_por(datos, &lista.signature_algorithm, lista.signature.raw_bytes(), emisor)?;
        // Una extensión crítica puede limitar qué cubre la lista, así que sin entenderla no prueba nada.
        if l.crl_extensions.iter().flatten().any(|e| e.critical) {
            return falla("La lista de revocación trae una restricción que no se reconoce.");
        }
        self.en_fecha(
            l.this_update.to_unix_duration().as_secs(),
            l.next_update.map(|t| t.to_unix_duration().as_secs()),
        )?;
        let serie = &c.c.tbs_certificate.serial_number;
        if l.revoked_certificates.iter().flatten().any(|r| r.serial_number == *serie) {
            return Err(Revocado(c.comun()).into());
        }
        self.evidencia.crl.insert(datos.to_vec());
        Ok(())
    }

    fn ocsp(&mut self, datos: &[u8], c: &Cert, emisor: &Cert) -> R<()> {
        let respuesta = OcspResponse::from_der(datos)?;
        let (OcspResponseStatus::Successful, Some(cuerpo)) = (respuesta.response_status, respuesta.response_bytes)
        else {
            return falla(format!("El servicio OCSP contestó {:?}.", respuesta.response_status));
        };
        let crudo = cuerpo.response.as_bytes();
        let basica = BasicOcspResponse::from_der(crudo)?;
        let firma = |quien: &Cert| firmado_por(crudo, &basica.signature_algorithm, basica.signature.raw_bytes(), quien);
        if firma(emisor).is_err() {
            // La autoridad puede delegar en otro certificado, emitido por ella y marcado para eso.
            let mut delegado = None;
            for d in basica.certs.iter().flatten() {
                let d = Cert { der: d.to_der()?, c: d.clone() };
                if d.uso_extendido(rfc5280::ID_KP_OCSP_SIGNING) && d.emitido_por(emisor) && firma(&d).is_ok() {
                    delegado = Some(d);
                }
            }
            let d = delegado.ok_or("La respuesta OCSP no está firmada por quien corresponde.")?;
            // El certificado del respondedor dura poco y pudo renovarse entre la firma y la consulta.
            let producida = basica.tbs_response_data.produced_at.0.to_unix_duration().as_secs();
            d.vigente(self.hora().max(producida.min(ahora())))?;
            if !tiene(&d.c.tbs_certificate.extensions, OCSP_SIN_REVISION) {
                self.por_lista(&d, emisor, Vec::new())?;
            }
            self.evidencia.certificados.insert(d.der);
        }
        let estado = basica
            .tbs_response_data
            .responses
            .iter()
            .find(|r| {
                identificar(c, emisor, r.cert_id.hash_algorithm.oid).is_ok_and(|id| {
                    r.cert_id.serial_number == id.serial_number
                        && r.cert_id.issuer_key_hash == id.issuer_key_hash
                        && r.cert_id.issuer_name_hash == id.issuer_name_hash
                })
            })
            .ok_or("La respuesta OCSP es de otro certificado.")?;
        self.en_fecha(
            estado.this_update.0.to_unix_duration().as_secs(),
            estado.next_update.as_ref().map(|t| t.0.to_unix_duration().as_secs()),
        )?;
        match &estado.cert_status {
            CertStatus::Good(_) => {}
            CertStatus::Revoked(_) => return Err(Revocado(c.comun()).into()),
            CertStatus::Unknown(_) => return falla("El servicio OCSP no conoce el certificado."),
        }
        self.evidencia.ocsp.insert(datos.to_vec());
        Ok(())
    }
}

fn revocado(e: &(dyn std::error::Error + 'static)) -> bool {
    e.is::<Revocado>()
}

/// Se distingue de los demás errores porque no se busca otra respuesta que lo contradiga.
#[derive(Debug)]
struct Revocado(String);

impl std::fmt::Display for Revocado {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "El certificado «{}» está REVOCADO.", self.0)
    }
}

impl std::error::Error for Revocado {}

/// Cómo nombra OCSP a un certificado: resúmenes del emisor y el número de serie.
fn identificar(c: &Cert, emisor: &Cert, algoritmo: ObjectIdentifier) -> R<CertId> {
    let emisor = &emisor.c.tbs_certificate;
    let resumir = |datos: &[u8]| match algoritmo {
        rfc5912::ID_SHA_1 => Ok(Sha1::digest(datos).to_vec()),
        rfc5912::ID_SHA_256 => Ok(Sha256::digest(datos).to_vec()),
        _ => falla("La respuesta OCSP usa un resumen no admitido."),
    };
    Ok(CertId {
        hash_algorithm: AlgorithmIdentifierOwned { oid: algoritmo, parameters: Some(Any::null()) },
        issuer_name_hash: OctetString::new(resumir(&emisor.subject.to_der()?)?)?,
        issuer_key_hash: OctetString::new(resumir(emisor.subject_public_key_info.subject_public_key.raw_bytes())?)?,
        serial_number: c.c.tbs_certificate.serial_number.clone(),
    })
}

fn pedido_ocsp(c: &Cert, emisor: &Cert) -> R<Vec<u8>> {
    let pedido = OcspRequest {
        tbs_request: TbsRequest {
            version: Default::default(),
            requestor_name: None,
            request_extensions: None,
            request_list: vec![Request {
                req_cert: identificar(c, emisor, rfc5912::ID_SHA_1)?,
                single_request_extensions: None,
            }],
        },
        optional_signature: None,
    };
    Ok(pedido.to_der()?)
}

fn tiene(extensiones: &Option<Extensions>, oid: ObjectIdentifier) -> bool {
    extensiones.iter().flatten().any(|e| e.extn_id == oid)
}

pub fn sella_tiempo(c: &Cert) -> bool {
    c.uso_extendido(rfc5280::ID_KP_TIME_STAMPING)
}

pub fn octetos(valor: &Any) -> R<&[u8]> {
    if valor.tag() != Tag::OctetString {
        return falla("Se esperaba un OCTET STRING.");
    }
    Ok(valor.value())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Las demás pruebas usan una autoridad propia. Esta comprueba una firma del BCCR de verdad.
    #[test]
    fn la_raiz_nacional_se_firma_sola() {
        let raiz = Cert::leer(crate::RAIZ_NACIONAL).unwrap();
        let (clave, algoritmo) = (raiz.clave().unwrap(), raiz.c.signature_algorithm.oid);
        let datos = raiz.c.tbs_certificate.to_der().unwrap();
        let firma = raiz.c.signature.raw_bytes();
        verificar(&clave, algoritmo, None, &datos, firma).unwrap();

        let mut otra = firma.to_vec();
        otra[100] ^= 1;
        assert!(verificar(&clave, algoritmo, None, &datos, &otra).is_err());
        assert!(verificar(&clave, algoritmo, None, &datos[1..], firma).is_err());
        assert!(verificar(&clave, algoritmo, None, &datos, &firma[1..]).is_err());
        assert!(verificar(&clave, rfc5912::SHA_1_WITH_RSA_ENCRYPTION, None, &datos, firma).is_err());
    }
}

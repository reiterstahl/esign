//! El contenedor CMS de la firma (CAdES dentro de PAdES) y los sellos de tiempo RFC 3161.

use crate::pki::{Cert, octetos, sella_tiempo, verificar};
use crate::red::Red;
use crate::{R, falla};
use cms::cert::{CertificateChoices, IssuerAndSerialNumber};
use cms::content_info::{CmsVersion, ContentInfo};
use cms::signed_data::{
    CertificateSet, EncapsulatedContentInfo, SignedData, SignerIdentifier, SignerInfo, SignerInfos,
};
use const_oid::ObjectIdentifier;
use const_oid::db::{rfc5911, rfc5912};
use der::asn1::{Int, OctetString, SetOfVec};
use der::{Any, Decode, Encode, Sequence, Tag, Tagged};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};
use spki::AlgorithmIdentifierOwned;
use x509_cert::attr::{Attribute, Attributes};
use x509_cert::ext::Extensions;
use x509_cert::ext::pkix::name::GeneralName;
use x509_tsp::{Accuracy, MessageImprint, TimeStampReq, TimeStampResp, TspVersion};

const FIRMA_CERTIFICADO: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.2.12");
const FIRMA_CERTIFICADO_V2: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.2.47");
const SELLO_DE_FIRMA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.2.14");
const TST_INFO: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.1.4");

fn atributo(oid: ObjectIdentifier, valor: Any) -> R<Attribute> {
    Ok(Attribute { oid, values: SetOfVec::try_from(vec![valor])? })
}

fn sha256() -> AlgorithmIdentifierOwned {
    AlgorithmIdentifierOwned { oid: rfc5912::ID_SHA_256, parameters: None }
}

/// Los atributos que firma la tarjeta. PAdES deja la hora del equipo fuera del CMS: va en /M.
pub fn atributos_firmados(resumen: &[u8], firmante: &Cert) -> R<Attributes> {
    // SigningCertificateV2 { { ESSCertIDv2 { SHA-256 del certificado } } }: fija qué certificado firmó.
    let mut v2 = vec![0x30, 0x24, 0x30, 0x22, 0x04, 0x20];
    v2.extend_from_slice(&Sha256::digest(&firmante.der));
    Ok(SetOfVec::try_from(vec![
        atributo(rfc5911::ID_CONTENT_TYPE, Any::encode_from(&rfc5911::ID_DATA)?)?,
        atributo(rfc5911::ID_MESSAGE_DIGEST, Any::new(Tag::OctetString, resumen)?)?,
        atributo(FIRMA_CERTIFICADO_V2, Any::new(Tag::Sequence, v2)?)?,
    ])?)
}

pub fn armar(atributos: Attributes, firma: &[u8], sello: &Sello, cadena: &[Cert]) -> R<Vec<u8>> {
    let hoja = &cadena[0].c.tbs_certificate;
    let certificados = cadena.iter().map(|c| CertificateChoices::Certificate(c.c.clone())).collect::<Vec<_>>();
    let datos = SignedData {
        version: CmsVersion::V1,
        digest_algorithms: SetOfVec::try_from(vec![sha256()])?,
        encap_content_info: EncapsulatedContentInfo { econtent_type: rfc5911::ID_DATA, econtent: None },
        certificates: Some(CertificateSet::try_from(certificados)?),
        crls: None,
        signer_infos: SignerInfos::try_from(vec![SignerInfo {
            version: CmsVersion::V1,
            sid: SignerIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
                issuer: hoja.issuer.clone(),
                serial_number: hoja.serial_number.clone(),
            }),
            digest_alg: sha256(),
            signed_attrs: Some(atributos),
            signature_algorithm: AlgorithmIdentifierOwned {
                oid: rfc5912::SHA_256_WITH_RSA_ENCRYPTION,
                parameters: Some(Any::null()),
            },
            signature: OctetString::new(firma)?,
            unsigned_attrs: Some(SetOfVec::try_from(vec![atributo(SELLO_DE_FIRMA, Any::from_der(&sello.der)?)?])?),
        }])?,
    };
    Ok(ContentInfo { content_type: rfc5911::ID_SIGNED_DATA, content: Any::encode_from(&datos)? }.to_der()?)
}

/// Un sello de tiempo ya comprobado, salvo la cadena de quien lo emitió.
pub struct Sello {
    pub der: Vec<u8>,
    pub autoridad: Cert,
    pub otros: Vec<Cert>,
    /// Segundos desde 1970.
    pub hora: u64,
    nonce: Option<Int>,
}

/// Una firma ya comprobada contra el documento, salvo la cadena de quien firmó.
pub struct Firma {
    pub firmante: Cert,
    pub otros: Vec<Cert>,
    /// El sello de tiempo que la acompaña, si lo tiene.
    pub sello: Option<Sello>,
}

/// Como `x509_tsp::TstInfo`, que rechaza las horas con fracción de segundo que permite la RFC 3161.
#[derive(Sequence)]
struct TstInfo {
    version: TspVersion,
    politica: ObjectIdentifier,
    message_imprint: MessageImprint,
    serie: Int,
    hora: Any,
    #[asn1(optional = "true")]
    precision: Option<Accuracy>,
    #[asn1(default = "Default::default")]
    ordenados: bool,
    #[asn1(optional = "true")]
    nonce: Option<Int>,
    #[asn1(context_specific = "0", tag_mode = "EXPLICIT", optional = "true")]
    tsa: Option<GeneralName>,
    #[asn1(context_specific = "1", tag_mode = "IMPLICIT", optional = "true")]
    extensiones: Option<Extensions>,
}

pub fn pedir_sello(red: &Red, url: &str, datos: &[u8]) -> R<Sello> {
    let mut nonce = [0; 8];
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    // Positivo y sin ceros a la izquierda, para que la forma DER sea única.
    nonce[0] = nonce[0] & 0x7f | 0x40;
    let resumen = Sha256::digest(datos);
    let pedido = TimeStampReq {
        version: TspVersion::V1,
        message_imprint: MessageImprint {
            hash_algorithm: sha256(),
            hashed_message: OctetString::new(resumen.to_vec())?,
        },
        req_policy: None,
        nonce: Some(Int::new(&nonce)?),
        cert_req: true,
        extensions: None,
    };
    let crudo = red.enviar(url, "application/timestamp-query", &pedido.to_der()?)?;
    let respuesta = TimeStampResp::from_der(&crudo)?;
    let Some(token) = respuesta.time_stamp_token else {
        return falla(format!("El servicio de sellos rechazó el pedido: {:?}", respuesta.status.status));
    };
    let sello = verificar_sello(&token.to_der()?, datos)?;
    if sello.nonce.as_ref().map(|n| n.as_bytes()) != Some(&nonce[..]) {
        return falla("El sello de tiempo es de otro pedido.");
    }
    Ok(sello)
}

/// Comprueba que el sello es de estos datos y que lo firmó quien dice.
pub fn verificar_sello(der: &[u8], datos: &[u8]) -> R<Sello> {
    let cms = Cms::abrir(der)?;
    if cms.tipo != TST_INFO {
        return falla("El sello de tiempo no trae la hora.");
    }
    let contenido = octetos(cms.contenido.as_ref().ok_or("El sello está vacío.")?)?;
    let info = TstInfo::from_der(contenido)?;
    let marca = &info.message_imprint;
    if marca.hashed_message.as_bytes() != resumir(marca.hash_algorithm.oid, datos)? {
        return falla("El sello de tiempo es de otro pedido.");
    }
    if !sella_tiempo(&cms.firmante) {
        return falla("El certificado del sello no sirve para sellar tiempo.");
    }
    cms.comprobar(contenido)?;
    let hora = instante(&info.hora)?;
    Ok(Sello { der: der.to_vec(), autoridad: cms.firmante, otros: cms.otros, hora, nonce: info.nonce })
}

/// Comprueba una firma CAdES sobre el documento y, si lo trae, su sello de tiempo.
pub fn verificar_firma(der: &[u8], documento: &[u8]) -> R<Firma> {
    let cms = Cms::abrir(der)?;
    if cms.tipo != rfc5911::ID_DATA || cms.contenido.is_some() {
        return falla("La firma no es del tipo que usan los PDF.");
    }
    cms.comprobar(documento)?;
    if !cms.certificado_declarado()? {
        return falla("La firma no declara qué certificado se usó.");
    }
    let mut sellos = cms.quien.unsigned_attrs.iter().flat_map(|a| a.iter()).filter(|a| a.oid == SELLO_DE_FIRMA);
    let sello = match (sellos.next(), sellos.next()) {
        (None, _) => None,
        (Some(a), None) if a.values.len() == 1 => {
            let token = a.values.get(0).expect("tiene uno").to_der()?;
            Some(verificar_sello(&token, cms.quien.signature.as_bytes())?)
        }
        _ => return falla("La firma trae más de un sello de tiempo."),
    };
    Ok(Firma { firmante: cms.firmante, otros: cms.otros, sello })
}

/// Un CMS con una sola firma, separado en sus partes.
struct Cms {
    tipo: ObjectIdentifier,
    contenido: Option<Any>,
    quien: SignerInfo,
    firmante: Cert,
    otros: Vec<Cert>,
}

impl Cms {
    fn abrir(der: &[u8]) -> R<Self> {
        let sobre = ContentInfo::from_der(der)?;
        if sobre.content_type != rfc5911::ID_SIGNED_DATA {
            return falla("No es un CMS firmado.");
        }
        let datos: SignedData = sobre.content.decode_as()?;
        let mut otros = Vec::new();
        for c in datos.certificates.iter().flat_map(|c| c.0.iter()) {
            if let CertificateChoices::Certificate(c) = c {
                otros.push(Cert { der: c.to_der()?, c: c.clone() });
            }
        }
        let [quien] = datos.signer_infos.0.as_slice() else { return falla("El CMS debe tener una sola firma.") };
        let SignerIdentifier::IssuerAndSerialNumber(id) = &quien.sid else {
            return falla("El CMS identifica al firmante de una forma no admitida.");
        };
        let posicion = otros
            .iter()
            .position(|c| {
                c.c.tbs_certificate.serial_number == id.serial_number && c.c.tbs_certificate.issuer == id.issuer
            })
            .ok_or("El CMS no incluye el certificado de quien firmó.")?;
        let firmante = otros.swap_remove(posicion);
        Ok(Self {
            tipo: datos.encap_content_info.econtent_type,
            contenido: datos.encap_content_info.econtent,
            quien: quien.clone(),
            firmante,
            otros,
        })
    }

    /// El valor de un atributo firmado. Falla si está repetido: no se sabría cuál vale.
    fn atributo(&self, oid: ObjectIdentifier) -> R<Option<&Any>> {
        let mut iguales = self.quien.signed_attrs.iter().flat_map(|a| a.iter()).filter(|a| a.oid == oid);
        match (iguales.next(), iguales.next()) {
            (None, _) => Ok(None),
            (Some(a), None) if a.values.len() == 1 => Ok(a.values.get(0)),
            _ => falla("El CMS trae un atributo repetido."),
        }
    }

    /// Que el resumen sea el de `contenido` y que la firma sea del certificado.
    fn comprobar(&self, contenido: &[u8]) -> R<()> {
        let quien = &self.quien;
        let atributos = quien.signed_attrs.as_ref().ok_or("El CMS no trae atributos firmados.")?;
        let declarado = self.atributo(rfc5911::ID_MESSAGE_DIGEST)?.ok_or("El CMS no trae su resumen.")?;
        if octetos(declarado)? != resumir(quien.digest_alg.oid, contenido)? {
            return falla("El contenido no coincide con lo que se firmó.");
        }
        let tipo = self.atributo(rfc5911::ID_CONTENT_TYPE)?.ok_or("El CMS no trae su tipo.")?;
        if tipo.decode_as::<ObjectIdentifier>()? != self.tipo {
            return falla("El CMS declara otro tipo de contenido.");
        }
        self.certificado_declarado()?;
        verificar(
            &self.firmante.clave()?,
            quien.signature_algorithm.oid,
            Some(quien.digest_alg.oid),
            &atributos.to_der()?,
            quien.signature.as_bytes(),
        )
    }

    /// Si los atributos firmados dicen qué certificado se usó. Falla si dicen que fue otro.
    fn certificado_declarado(&self) -> R<bool> {
        let der = &self.firmante.der;
        let (declarado, real) = if let Some(v2) = self.atributo(FIRMA_CERTIFICADO_V2)? {
            let v2: Declarados<DeclaradoV2> = v2.decode_as()?;
            let d = v2.certificados.into_iter().next().ok_or("El CMS no dice qué certificado se usó.")?;
            (d.resumen, resumir(d.algoritmo.map_or(rfc5912::ID_SHA_256, |a| a.oid), der)?)
        } else if let Some(v1) = self.atributo(FIRMA_CERTIFICADO)? {
            let v1: Declarados<DeclaradoV1> = v1.decode_as()?;
            let d = v1.certificados.into_iter().next().ok_or("El CMS no dice qué certificado se usó.")?;
            (d.resumen, Sha1::digest(der).to_vec())
        } else {
            return Ok(false);
        };
        if declarado.as_bytes() != real {
            return falla("El CMS declara que se firmó con otro certificado.");
        }
        Ok(true)
    }
}

/// `SigningCertificate` y `SigningCertificateV2`, de la RFC 5035.
#[derive(Sequence)]
struct Declarados<T: for<'a> Decode<'a> + Encode + der::FixedTag> {
    certificados: Vec<T>,
    #[asn1(optional = "true")]
    politicas: Option<Any>,
}

#[derive(Sequence)]
struct DeclaradoV1 {
    resumen: OctetString,
    #[asn1(optional = "true")]
    emisor: Option<Any>,
}

#[derive(Sequence)]
struct DeclaradoV2 {
    #[asn1(optional = "true")]
    algoritmo: Option<AlgorithmIdentifierOwned>,
    resumen: OctetString,
    #[asn1(optional = "true")]
    emisor: Option<Any>,
}

fn resumir(algoritmo: ObjectIdentifier, datos: &[u8]) -> R<Vec<u8>> {
    Ok(match algoritmo {
        rfc5912::ID_SHA_256 => Sha256::digest(datos).to_vec(),
        rfc5912::ID_SHA_384 => Sha384::digest(datos).to_vec(),
        rfc5912::ID_SHA_512 => Sha512::digest(datos).to_vec(),
        otro => return falla(format!("El CMS usa un resumen no admitido: {otro}")),
    })
}

/// Una GeneralizedTime en UTC, con o sin fracción de segundo.
fn instante(hora: &Any) -> R<u64> {
    let texto = std::str::from_utf8(hora.value())?;
    let (entero, fraccion) = texto
        .strip_suffix('Z')
        .ok_or("La hora del sello no está en UTC.")?
        .split_at_checked(14)
        .ok_or("La hora del sello está incompleta.")?;
    let con_forma = entero.bytes().all(|b| b.is_ascii_digit())
        && (fraccion.is_empty()
            || fraccion.strip_prefix('.').is_some_and(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit())));
    if hora.tag() != Tag::GeneralizedTime || !con_forma {
        return falla("La hora del sello no se entiende.");
    }
    let n = |r: std::ops::Range<usize>| entero[r].parse::<u8>();
    let fecha = der::DateTime::new(entero[..4].parse()?, n(4..6)?, n(6..8)?, n(8..10)?, n(10..12)?, n(12..14)?)?;
    Ok(fecha.unix_duration().as_secs())
}

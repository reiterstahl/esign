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
use sha2::{Digest, Sha256, Sha384, Sha512};
use spki::AlgorithmIdentifierOwned;
use x509_cert::attr::{Attribute, Attributes};
use x509_cert::ext::Extensions;
use x509_cert::ext::pkix::name::GeneralName;
use x509_tsp::{Accuracy, MessageImprint, TimeStampReq, TimeStampResp, TspVersion};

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
    if token.content_type != rfc5911::ID_SIGNED_DATA {
        return falla("El sello de tiempo no es un CMS firmado.");
    }
    let firmado: SignedData = token.content.decode_as()?;
    if firmado.encap_content_info.econtent_type != TST_INFO {
        return falla("El sello de tiempo no trae la hora.");
    }
    let contenido = octetos(firmado.encap_content_info.econtent.as_ref().ok_or("El sello está vacío.")?)?;
    let info = TstInfo::from_der(contenido)?;
    if info.message_imprint.hashed_message.as_bytes() != resumen.as_slice()
        || info.message_imprint.hash_algorithm.oid != rfc5912::ID_SHA_256
        || info.nonce.as_ref().map(|n| n.as_bytes()) != Some(&nonce[..])
        || info.hora.tag() != Tag::GeneralizedTime
    {
        return falla("El sello de tiempo es de otro pedido.");
    }

    let mut certificados = Vec::new();
    for c in firmado.certificates.iter().flat_map(|c| c.0.iter()) {
        if let CertificateChoices::Certificate(c) = c {
            certificados.push(Cert { der: c.to_der()?, c: c.clone() });
        }
    }
    let [quien] = firmado.signer_infos.0.as_slice() else { return falla("El sello debe tener una sola firma.") };
    let SignerIdentifier::IssuerAndSerialNumber(id) = &quien.sid else {
        return falla("Sello con un firmante no admitido.");
    };
    let posicion = certificados
        .iter()
        .position(|c| c.c.tbs_certificate.serial_number == id.serial_number && c.c.tbs_certificate.issuer == id.issuer)
        .ok_or("El sello no incluye el certificado de quien lo emitió.")?;
    let autoridad = certificados.swap_remove(posicion);
    if !sella_tiempo(&autoridad) {
        return falla("El certificado del sello no sirve para sellar tiempo.");
    }
    let atributos = quien.signed_attrs.as_ref().ok_or("El sello no trae atributos firmados.")?;
    let esperado = match quien.digest_alg.oid {
        rfc5912::ID_SHA_256 => Sha256::digest(contenido).to_vec(),
        rfc5912::ID_SHA_384 => Sha384::digest(contenido).to_vec(),
        rfc5912::ID_SHA_512 => Sha512::digest(contenido).to_vec(),
        otro => return falla(format!("El sello usa un resumen no admitido: {otro}")),
    };
    let declarado = atributos.iter().find(|a| a.oid == rfc5911::ID_MESSAGE_DIGEST).and_then(|a| a.values.get(0));
    if octetos(declarado.ok_or("El sello no trae su resumen.")?)? != esperado {
        return falla("El contenido del sello no coincide con su firma.");
    }
    verificar(
        &autoridad.clave()?,
        quien.signature_algorithm.oid,
        Some(quien.digest_alg.oid),
        &atributos.to_der()?,
        quien.signature.as_bytes(),
    )?;
    Ok(Sello { der: token.to_der()?, autoridad, otros: certificados })
}

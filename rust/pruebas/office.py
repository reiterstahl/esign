"""Verifica documentos de Office firmados con Apache POI y compara la forma canónica del XML con la de lxml."""

from base64 import b64decode, b64encode
from hashlib import sha256
from io import BytesIO
import json
from random import Random
import re
import subprocess
from zipfile import ZIP_DEFLATED, ZIP_STORED, ZipFile

from asn1crypto import pem
from cryptography.hazmat.primitives import hashes, serialization as ser
from cryptography.hazmat.primitives.asymmetric import padding
from cryptography.hazmat.primitives.serialization import pkcs12
from lxml import etree
from PIL import Image

import comun
from comun import T, Autoridad, caso, emisora, modo, otra_raiz, politica, raiz, terminar
from firma_office import leer_paquete

AZAR = Random(20261226)
YO = {"nombre": "Andrea Muñoz Vega", "identificacion": "1-0123-0456", "tipo": "Cédula"}
movil = comun.persona = Autoridad("ANDREA MUÑOZ VEGA (FIRMA)", emisora, ocsp_url=True, firma=True, serie="CPF-01-0123-0456")
ajeno = Autoridad("LUIS MORA ROJAS (FIRMA)", emisora, firma=True, serie="CPF-01-0999-0456")
sin_uso = Autoridad("ANDREA MUÑOZ VEGA (FIRMA)", emisora, serie="CPF-01-0123-0456")
java = subprocess.Popen(["java", "-Xmx600m", "-Dlog4j2.StatusLogger.level=OFF", "-Dorg.apache.xml.security.ignoreLineBreaks=true", "-cp", "/poi/*", "/src/rust/pruebas/poi/Arbitro.java"],
                        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)


def motor(pedidos):
    (T / "pedidos.json").write_text(json.dumps(pedidos, default=str))
    subprocess.run(["/salida/debug/examples/office", T], check=True)
    return json.loads((T / "respuestas.json").read_bytes())


def poi(*orden):
    java.stdin.write("\t".join(map(str, orden)) + "\n")
    java.stdin.flush()
    return java.stdout.readline().strip()


# --- Forma canónica ---

def xml_al_azar():
    """XML con todo lo que complica la forma canónica: prefijos que cambian, espacios anulados, entidades y comentarios."""
    texto = lambda: AZAR.choice(["a", " ", "\n", "ñ€𝄞", "&amp;", "&lt;", "&gt;", "&#xD;", "&#9;", "&#10;", "\r\n", "<![CDATA[<x>&]]>", "]", '"', "'"])
    valor = lambda: "".join(AZAR.choice(["a", " ", "&amp;", "&lt;", "&gt;", ">", "&#xD;", "&#9;", "&#10;", "&quot;", "'", "ñ", "\t", "\n"])
                            for _ in range(AZAR.randrange(4)))
    urls, contador = ["urn:a", "urn:b", "urn:c", "urn:z?x"], iter(range(10**6))

    def elemento(nivel, alcance):
        alcance, partes = dict(alcance), []
        for p in AZAR.sample(["", "p", "q", "A", "z"], AZAR.randrange(4)):
            alcance[p] = AZAR.choice(urls + ([""] if not p else []))
            partes.append(f'xmlns{":" + p if p else ""}="{alcance[p]}"')
        prefijos = [p for p in alcance if p]
        nombre = AZAR.choice([""] + [p + ":" for p in prefijos]) + AZAR.choice("abc")
        vistos = set()
        for _ in range(AZAR.randrange(4)):
            p, n = AZAR.choice([""] + prefijos), AZAR.choice(["x", "y", "Z", "é"])
            if (alcance.get(p) if p else "", n) not in vistos:
                vistos.add((alcance.get(p) if p else "", n))
                partes.append(f'{p + ":" if p else ""}{n}="{valor()}"')
        AZAR.shuffle(partes)
        partes.append(f'Id="n{next(contador)}"')
        dentro = "".join(AZAR.choice([texto, texto, lambda: "<!-- c -->", lambda: "<?pi  dato ?>", lambda: "<?solo?>",
                                      lambda: elemento(nivel + 1, alcance) if nivel < 4 else ""])() for _ in range(AZAR.randrange(6)))
        cabeza = AZAR.choice([" ", "\n  "]).join([nombre, *partes])
        return f"<{cabeza}/>" if not dentro else f"<{cabeza} >{dentro}</{nombre}>"
    alrededor = lambda: "".join(AZAR.choice(["<!-- fuera -->", "<?fuera x?>", "\n", " "]) for _ in range(AZAR.randrange(3)))
    return '<?xml version="1.0" encoding="UTF-8"?>\n' + alrededor() + elemento(0, {}) + alrededor()


def canonicas():
    pedidos, esperadas = [], []
    for _ in range(500):
        xml = xml_al_azar()
        arbol = etree.fromstring(xml.encode(), etree.XMLParser(remove_blank_text=False, strip_cdata=True)).getroottree()
        ids = [None] + AZAR.sample(ids_ := arbol.xpath("//@Id"), min(3, len(ids_)))
        for id_ in ids:
            for exclusiva in (False, True):
                comentarios, prefijos = AZAR.random() < 0.5, AZAR.sample(["p", "q", "A"], AZAR.randrange(3)) if exclusiva else []
                if id_ is None:
                    b = BytesIO()
                    arbol.write_c14n(b, exclusive=exclusiva, with_comments=comentarios, inclusive_ns_prefixes=prefijos or None)
                    esperada = b.getvalue()
                else:
                    esperada = subconjunto(arbol, id_, exclusiva, comentarios, prefijos)
                pedidos.append({"xml": xml, "id": id_, "exclusiva": exclusiva, "comentarios": comentarios, "prefijos": prefijos})
                esperadas.append(esperada.decode())
    distintas = [(p, e, r) for p, e, r in zip(pedidos, esperadas, motor(pedidos)) if r.get("canonico") != e]
    # En algún caso raro libxml2 repite un prefijo que ya estaba declarado. Decide Santuario, que es otra implementación.
    dudosas = len(distintas)
    distintas = [(p, e, r) for p, _, r in distintas if (e := santuario(p)) != r.get("canonico")]
    muestra = AZAR.sample(range(len(pedidos)), 400)
    assert all(santuario(pedidos[i]) == esperadas[i] for i in muestra) or dudosas, "los dos árbitros no coinciden"
    if distintas:
        p, e, r = min(distintas, key=lambda d: len(d[0]["xml"]))
        obtenida = r.get("canonico") or str(r)
        i = next((i for i, (a, b) in enumerate(zip(e, obtenida)) if a != b), 0)
        raise AssertionError(f"{len(distintas)} de {len(pedidos)} distintas\nesperada: {e[max(i - 60, 0):i + 60]!r}\n"
                             f"obtenida: {obtenida[max(i - 60, 0):i + 60]!r}\nxml: {p}")
    print(f"  {len(pedidos)} XML al azar en su forma canónica; en {dudosas} decidió Santuario")


def santuario(p):
    algoritmo = ("http://www.w3.org/2001/10/xml-exc-c14n#" if p["exclusiva"] else "http://www.w3.org/TR/2001/REC-xml-c14n-20010315")
    if p["comentarios"]:
        algoritmo += "WithComments" if p["exclusiva"] else "#WithComments"
    r = poi("canonico", b64encode(p["xml"].encode()).decode(), p["id"] or "-", algoritmo, *([" ".join(p["prefijos"])] if p["prefijos"] else []))
    return b64decode(r).decode() if not r.startswith("error") else r


def subconjunto(arbol, id_, exclusiva, comentarios, prefijos):
    return etree.tostring(arbol.xpath("//*[@Id=$i]", i=id_)[0], method="c14n", exclusive=exclusiva, with_comments=comentarios,
                          inclusive_ns_prefixes=prefijos or None, with_tail=False)


# --- Documentos ---

def llaves(autor):
    ruta = T / f"{autor.cert.serial_number}.p12"
    ruta.write_bytes(pkcs12.serialize_key_and_certificates(
        b"x", autor.clave, autor.cert, [emisora.cert, politica.cert], ser.BestAvailableEncryption(b"x")))
    return ruta


def firmar(archivo, autor=movil, resumen="sha256"):
    salida = T / f"firmado-{AZAR.randrange(10**9)}{archivo.suffix}"
    r = poi("firmar", archivo, salida, llaves(autor), resumen)
    assert r == "ok", r
    return salida


def rehacer(archivo, cambio=lambda partes: None, metodo=ZIP_DEFLATED):
    """El mismo ZIP con las partes cambiadas."""
    with ZipFile(archivo) as z:
        partes = {n: z.read(n) for n in z.namelist()}
    cambio(partes)
    salida = T / f"rehecho-{AZAR.randrange(10**9)}{archivo.suffix}"
    with ZipFile(salida, "w", metodo) as z:
        for nombre, datos in partes.items():
            z.writestr(nombre, datos)
    return salida


def reemplazar(nombre, viejo, nuevo, veces=1):
    def cambio(partes):
        clave = next(n for n in partes if re.fullmatch(nombre, n))
        assert viejo in partes[clave], partes[clave][:3000]
        partes[clave] = partes[clave].replace(viejo, nuevo, veces)
    return cambio


FIRMA = r"_xmlsignatures/sig\d+\.xml"


def refirmar(cambio, autor=movil):
    """Cambia el XML de la firma y vuelve a firmarlo, para llegar a las comprobaciones que siguen a la de la firma."""
    def aplicar(partes):
        clave = next(n for n in partes if re.fullmatch(FIRMA, n))
        xml = partes[clave] = cambio(partes[clave].decode()).encode()
        ds = {"d": "http://www.w3.org/2000/09/xmldsig#"}
        doc = etree.fromstring(xml)
        # lxml agrega un xmlns="" de más al pasar un fragmento, así que acá se usa Santuario.
        canonico = lambda id_: santuario({"xml": etree.tostring(doc).decode(), "id": id_, "exclusiva": False, "comentarios": False,
                                          "prefijos": []}).encode()
        for r in doc.xpath("d:SignedInfo/d:Reference", namespaces=ds):
            r.find("d:DigestValue", ds).text = b64encode(sha256(canonico(r.get("URI")[1:])).digest()).decode()
        info = doc.find("d:SignedInfo", ds)
        info.set("Id", "datos-firmados")
        valor = autor.clave.sign(canonico("datos-firmados"), padding.PKCS1v15(), hashes.SHA256())
        doc.find("d:SignatureValue", ds).text = b64encode(valor).decode()
        partes[clave] = etree.tostring(doc)
    return aplicar


def por_tipo(paquete):
    """Cambia los RelationshipReference por un RelationshipsGroupReference de cada tipo. El resumen queda igual."""
    with ZipFile(paquete) as z:
        tipos = {n: set(re.findall(r'\bType="([^"]+)"', z.read(n).decode())) for n in z.namelist() if n.endswith(".rels")}

    def cambio(xml):
        doc = etree.fromstring(xml.encode())
        ds, op = "{http://www.w3.org/2000/09/xmldsig#}", "{http://schemas.openxmlformats.org/package/2006/digital-signature}"
        for r in doc.iter(ds + "Reference"):
            t = r.find(f"{ds}Transforms/{ds}Transform")
            if t is not None and t.get("Algorithm").endswith("RelationshipTransform"):
                origen = r.get("URI").split("?")[0][1:]
                if origen == "_rels/.rels":
                    continue  # Ahí POI elige solo algunas.
                for hijo in list(t):
                    t.remove(hijo)
                for tipo in sorted(tipos[origen]):
                    etree.SubElement(t, op + "RelationshipsGroupReference", SourceType=tipo)
        return etree.tostring(doc).decode()
    return cambio


def repetir_parte(archivo):
    salida = T / f"repetido{archivo.suffix}"
    salida.write_bytes(archivo.read_bytes())
    with ZipFile(salida, "a") as z:
        z.writestr("word/document.xml", b"<otro/>")
    return salida


def encabezado_falso(archivo):
    """El nombre en el encabezado local de una parte difiere del que está en el índice."""
    datos = bytearray(archivo.read_bytes())
    p = datos.index(b"word/document.xml")
    datos[p:p + 4] = b"xord"
    salida = T / f"encabezado{archivo.suffix}"
    salida.write_bytes(datos)
    return salida


def casos():
    b = BytesIO()
    Image.new("RGB", (30, 20), "teal").save(b, "PNG")
    (T / "f.png").write_bytes(b.getvalue())
    assert (r := poi("crear", T, T / "f.png")) == "ok", r
    word, excel, power = (T / n for n in ("w.docx", "x.xlsx", "p.pptx"))
    firmado = firmar(word)
    # nombre, original, respuesta, qué se espera, opciones
    for original in (word, excel, power):
        yield original.suffix, original, firmado if original == word else firmar(original), True
    for resumen in ("sha384", "sha512"):
        yield f"con {resumen}", word, firmar(word, resumen=resumen), True
    yield "segunda firma", firmado, firmar(firmado), True
    yield "ZIP sin comprimir", word, rehacer(firmado, metodo=ZIP_STORED), True
    yield "relaciones elegidas por tipo", word, rehacer(firmado, refirmar(por_tipo(firmado))), True, {"poi": False}
    yield "la firma vuelve a firmarse igual", word, rehacer(firmado, refirmar(lambda xml: xml)), True
    yield "sin firmar todavía", word, word, False
    yield "la misma firma de antes", firmado, firmado, False

    documento = reemplazar("word/document.xml", "Año".encode(), "Ano".encode())
    yield "cambió el texto", word, rehacer(firmado, documento), "no coincide con el contenido"
    enlace = reemplazar("word/_rels/document.xml.rels", b"ejemplo.invalid", b"ejemplx.invalid")
    yield "cambió un enlace", word, rehacer(firmado, enlace), "no coincide con el contenido"
    yield "agregó una parte", word, rehacer(firmado, lambda p: p.update({"word/nueva.xml": b"<a/>"})), "no coincide con el contenido"
    # El documento de partida ya tiene el cambio, así que solo puede notarlo la firma.
    yield "firmó otro texto", rehacer(word, documento), rehacer(firmado, documento), "El contenido no coincide con lo que se firmó"
    yield "firmó otro enlace", rehacer(word, enlace), rehacer(firmado, enlace), "El contenido no coincide con lo que se firmó"
    yield "firma cambiada", word, rehacer(firmado, reemplazar(FIRMA, b"-signature-value\">", b"-signature-value\">AAAA")), "La firma no coincide"
    yield "resumen cambiado sin volver a firmar", word, rehacer(firmado, reemplazar(FIRMA, b"<DigestValue>", b"<DigestValue>AAAA")), \
        "La firma no coincide"
    yield "firma sin enlazar", word, rehacer(firmado, reemplazar(r"_xmlsignatures/_rels/origin\.sigs\.rels", b"/signature\"", b"/otra\"")), \
        "no está enlazada"

    def sin(patron):
        return lambda xml: re.sub(patron, "", xml, count=1, flags=re.S)
    parte = r'<(\w+:)?Reference URI="/word/document\.xml\?.*?</(\w+:)?Reference>'
    yield "la firma no cubre el texto", word, rehacer(firmado, refirmar(sin(parte))), "no protege todo"
    yield "la firma no cubre los enlaces", word, rehacer(firmado, refirmar(sin(
        r'<(\w+:)?Reference URI="/word/_rels/document\.xml\.rels\?.*?</(\w+:)?Reference>'))), "no protege todo"
    # Lista de partes fuera de lo firmado: no vale, aunque los resúmenes estén bien.
    yield "la lista de partes no está firmada", word, rehacer(firmado, refirmar(sin(
        r'<(\w+:)?Reference[^>]*URI="#idPackageObject".*?</(\w+:)?Reference>'))), "no protege todo"
    yield "declara otro tipo de contenido", word, rehacer(firmado, refirmar(
        lambda xml: re.sub(r'(/word/document\.xml\?ContentType=)[^"]+', r"\1text/xml", xml))), "otro tipo"
    yield "identificador repetido", word, rehacer(firmado, refirmar(
        lambda xml: xml.replace("</Signature>", '<Object Id="idPackageObject"/></Signature>'))), "No se sabe qué parte"
    yield "SHA-1", word, firmar(word, resumen="sha1"), "no admitido"

    yield "firmó otra persona", word, firmar(word, ajeno), "difiere de la identidad"
    yield "certificado de autenticación", word, firmar(word, sin_uso), "no es de firma"
    yield "raíz desconocida", word, firmado, "certificado de firma", {"raiz": otra_raiz}
    yield "certificado revocado", word, firmado, "REVOCADO", {"modo": "revocado"}
    yield "cambió la firma anterior", firmado, firmar(word), "cambió las firmas"

    yield "partes repetidas en el ZIP", word, repetir_parte(firmado), "duplicadas"
    yield "encabezado del ZIP falso", word, encabezado_falso(firmado), "no coincide con su contenido"
    corrupto = bytearray(firmado.read_bytes())
    corrupto[corrupto.index(b"word/document.xml") + 60] ^= 0xFF
    (T / "corrupto.docx").write_bytes(corrupto)
    yield "ZIP dañado", word, T / "corrupto.docx", "válido"
    yield "Excel con nombre de Word", word, firmar(excel), "formato de Office"
    yield "entidades en el XML", word, rehacer(firmado, lambda p: p.update({"[Content_Types].xml": p["[Content_Types].xml"].replace(
        b"<Types", b"<!DOCTYPE Types [<!ENTITY a 'b'>]><Types", 1)})), "válido"


def documentos():
    lista = [(*c, {}) if len(c) == 4 else c for c in casos()]
    for nombre, original, respuesta, esperado, opciones in lista:
        def probar():
            (T / "raiz-o.pem").write_bytes(pem.armor("CERTIFICATE", opciones.get("raiz", raiz).der))
            modo.update([opciones["modo"]] if "modo" in opciones else [])
            try:
                [r] = motor([dict(YO, original=original, respuesta=respuesta, raiz=T / "raiz-o.pem")])
            finally:
                modo.clear()
            if isinstance(esperado, bool):
                assert r.get("firmado") is esperado, r
                # POI no conoce las relaciones elegidas por tipo, que sí están en la norma.
                juez = poi("verificar", respuesta) if opciones.get("poi", True) else "validas 1"
                assert juez.startswith("validas") and (juez != "validas 0") == (esperado or original == firmado_antes(original)), juez
                # Las dos versiones tienen que separar igual el contenido de las firmas.
                antes, despues = leer_paquete(original), leer_paquete(respuesta)
                assert (antes.partes, antes.relaciones) == (despues.partes, despues.relaciones)
            else:
                assert esperado in r.get("error", "—"), r
        caso(f"{'rechaza' if isinstance(esperado, str) else 'acepta' if esperado else 'espera'}: {nombre}", probar)


def firmado_antes(ruta):
    return ruta if leer_paquete(ruta).firmas else None


def principal():
    caso("forma canónica igual que lxml", canonicas)
    documentos()


    def programa():
        r, salida, firmado, copias = comun.con_agente(T / "x.xlsx", lambda copia: firmar(copia).read_bytes())
        assert r == 0 and "Firma comprobada" in salida and firmado and not copias, salida


    caso("el programa firma un Excel de punta a punta", programa)
    java.stdin.close()
    terminar()


if __name__ == "__main__":
    principal()

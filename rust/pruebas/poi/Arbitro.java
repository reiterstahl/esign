import java.io.*;
import java.net.URI;
import java.nio.file.*;
import java.security.*;
import java.security.cert.X509Certificate;
import java.util.*;
import org.apache.poi.common.usermodel.HyperlinkType;
import org.apache.poi.openxml4j.opc.*;
import org.apache.poi.poifs.crypt.HashAlgorithm;
import org.apache.poi.poifs.crypt.dsig.*;
import org.apache.poi.util.Units;
import org.apache.poi.xslf.usermodel.*;
import org.apache.poi.xssf.usermodel.*;
import org.apache.poi.xwpf.usermodel.*;

/** Firma y verifica documentos de Office con Apache POI. Lee órdenes de la entrada, una por línea y separadas por tabuladores. */
public class Arbitro {
    public static void main(String[] a) throws Exception {
        var entrada = new BufferedReader(new InputStreamReader(System.in, "UTF-8"));
        for (String linea; (linea = entrada.readLine()) != null; ) {
            String[] o = linea.split("\t");
            String r;
            try {
                r = switch (o[0]) {
                    case "crear" -> crear(o[1], o[2]);
                    case "canonico" -> canonico(o);
                    case "firmar" -> firmar(o[1], o[2], o[3], o[4]);
                    default -> verificar(o[1]);
                };
            } catch (Throwable e) {
                r = "error " + e; for (var x = e.getCause(); x != null; x = x.getCause()) r += " ← " + x;
            }
            System.out.println(r.replace('\n', ' '));
        }
    }

    /** La forma canónica según Apache Santuario: XML en base64, identificador o «-», algoritmo y prefijos. */
    static String canonico(String[] o) throws Exception {
        org.apache.xml.security.Init.init();
        var f = javax.xml.parsers.DocumentBuilderFactory.newInstance();
        f.setNamespaceAware(true);
        org.w3c.dom.Node nodo = f.newDocumentBuilder().parse(new ByteArrayInputStream(Base64.getDecoder().decode(o[1])));
        if (!o[2].equals("-"))
            nodo = (org.w3c.dom.Node) javax.xml.xpath.XPathFactory.newInstance().newXPath()
                .evaluate("//*[@Id='" + o[2] + "']", nodo, javax.xml.xpath.XPathConstants.NODE);
        var c = org.apache.xml.security.c14n.Canonicalizer.getInstance(o[3]);
        var s = new ByteArrayOutputStream();
        if (o.length > 4) c.canonicalizeSubtree(nodo, o[4], s); else c.canonicalizeSubtree(nodo, s);
        return Base64.getEncoder().encodeToString(s.toByteArray());
    }

    static String crear(String carpeta, String imagen) throws Exception {
        byte[] foto = Files.readAllBytes(Path.of(imagen));
        try (var d = new XWPFDocument(); var s = new FileOutputStream(carpeta + "/w.docx")) {
            d.createParagraph().createRun().setText("Año 2026 & «ñandú» <fin>");
            d.createParagraph().createRun().addPicture(new ByteArrayInputStream(foto), Document.PICTURE_TYPE_PNG, "f.png", Units.toEMU(50), Units.toEMU(50));
            var p = d.createParagraph();
            var id = p.getPart().getPackagePart().addExternalRelationship("https://ejemplo.invalid/?a=1&b=2", XWPFRelation.HYPERLINK.getRelation()).getId();
            p.getCTP().addNewHyperlink().setId(id);
            d.createHeader(org.apache.poi.wp.usermodel.HeaderFooterType.DEFAULT).createParagraph().createRun().setText("Encabezado");
            d.write(s);
        }
        try (var l = new XSSFWorkbook(); var s = new FileOutputStream(carpeta + "/x.xlsx")) {
            for (int i = 0; i < 12; i++) {
                var c = l.createSheet("Hoja " + i).createRow(0).createCell(0);
                c.setCellValue("Dato " + i);
                var h = l.getCreationHelper().createHyperlink(HyperlinkType.URL);
                h.setAddress("https://ejemplo.invalid/" + i);
                c.setHyperlink(h);
            }
            l.write(s);
        }
        try (var p = new XMLSlideShow(); var s = new FileOutputStream(carpeta + "/p.pptx")) {
            var foto2 = p.addPicture(foto, org.apache.poi.sl.usermodel.PictureData.PictureType.PNG);
            for (int i = 0; i < 2; i++) p.createSlide().createPicture(foto2);
            p.write(s);
        }
        return "ok";
    }

    static String firmar(String archivo, String salida, String llaves, String resumen) throws Exception {
        var almacen = KeyStore.getInstance("PKCS12");
        try (var f = new FileInputStream(llaves)) { almacen.load(f, "x".toCharArray()); }
        String alias = almacen.aliases().nextElement();
        var cadena = new ArrayList<X509Certificate>();
        for (var c : almacen.getCertificateChain(alias)) cadena.add((X509Certificate) c);
        Files.copy(Path.of(archivo), Path.of(salida), StandardCopyOption.REPLACE_EXISTING);
        var c = new SignatureConfig();
        c.setKey((PrivateKey) almacen.getKey(alias, "x".toCharArray()));
        c.setSigningCertificateChain(cadena);
        c.setDigestAlgo(HashAlgorithm.valueOf(resumen));
        c.setAllowMultipleSignatures(true);
        try (var paquete = OPCPackage.open(salida, PackageAccess.READ_WRITE)) {
            var s = new SignatureInfo();
            s.setOpcPackage(paquete);
            s.setSignatureConfig(c);
            s.confirmSignature();
        }
        return "ok";
    }

    static String verificar(String archivo) throws Exception {
        try (var paquete = OPCPackage.open(archivo, PackageAccess.READ)) {
            var s = new SignatureInfo();
            s.setOpcPackage(paquete);
            var c = new SignatureConfig();
            c.setSecureValidation(false); // Un PowerPoint pasa las 30 partes que Java admite por defecto.
            s.setSignatureConfig(c);
            int validas = 0;
            for (var parte : s.getSignatureParts()) if (parte.validate()) validas++; else return "invalida";
            return "validas " + validas;
        }
    }
}

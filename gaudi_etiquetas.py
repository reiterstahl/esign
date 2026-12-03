"""Reconoce la etiqueta del sello invisible que GAUDI añade a algunos PDF etiquetados."""

from pyhanko.pdf_utils import generic as pdf
from pyhanko.pdf_utils.reader import RawPdfPath
from pyhanko.sign.diff_analysis import DEFAULT_DIFF_POLICY, ModificationLevel, StandardDiffPolicy
from pyhanko.sign.diff_analysis.rules_api import Context, ReferenceUpdate, WhitelistRule


def _sin_claves(diccionario, *claves):
    return {clave: valor for clave, valor in diccionario.items() if clave not in claves}


class EtiquetaSelloGaudi(WhitelistRule):
    """Solo permite anexar un Form para un campo de sello ya verificado."""

    def __init__(self, sellos):
        self.sellos = {sello.signed_revision: sello for sello in sellos}

    def apply(self, old, new):
        sello = self.sellos.get(new.revision)
        if sello is None or not isinstance(sello.sig_field.container_ref, pdf.Reference):
            return

        try:
            cambios = self._cambios(old, new, sello.sig_field.container_ref, sello.sig_field.raw_get("/V"))
        except (KeyError, IndexError, TypeError, AttributeError):
            return
        yield from cambios

    def _cambios(self, anterior, nueva, campo_ref, valor_sello):
        # El padre /Document de Word y su árbol deben conservar las mismas referencias.
        raiz_anterior = anterior.root["/StructTreeRoot"]
        raiz_nueva = nueva.root["/StructTreeRoot"]
        if (type(raiz_anterior) is not pdf.DictionaryObject or type(raiz_nueva) is not pdf.DictionaryObject
                or raiz_anterior.container_ref != raiz_nueva.container_ref
                or _sin_claves(raiz_anterior, "/ParentTree", "/ParentTreeNextKey")
                != _sin_claves(raiz_nueva, "/ParentTree", "/ParentTreeNextKey")):
            return ()
        hijos = raiz_anterior.raw_get("/K")
        if not isinstance(hijos, pdf.ArrayObject) or len(hijos) != 1:
            return ()
        padre_ref = hijos.raw_get(0).reference
        padre_anterior = anterior(padre_ref)
        padre_nuevo = nueva(padre_ref)
        hijos_anteriores, hijos_nuevos = padre_anterior.raw_get("/K"), padre_nuevo.raw_get("/K")
        if (type(padre_anterior) is not pdf.DictionaryObject or type(padre_nuevo) is not pdf.DictionaryObject
                or padre_anterior["/S"] != "/Document"
                or _sin_claves(padre_anterior, "/K") != _sin_claves(padre_nuevo, "/K")
                or not isinstance(hijos_anteriores, pdf.ArrayObject)
                or not isinstance(hijos_nuevos, pdf.ArrayObject)
                or list(hijos_nuevos)[:-1] != hijos_anteriores):
            return ()

        previa = nueva.reader.get_historical_resolver(nueva.revision - 1)
        referencias_nuevas = nueva.explicit_refs_in_revision()

        def creada(ref):
            return ref in referencias_nuevas and previa.is_ref_unassignable(ref)

        campo = nueva(campo_ref)
        clave = raiz_anterior["/ParentTreeNextKey"]
        etiqueta_ref = hijos_nuevos.raw_get(-1)
        if (type(campo) is not pdf.DictionaryObject or not isinstance(clave, pdf.NumberObject)
                or not creada(campo_ref) or not creada(etiqueta_ref.reference)
                or campo["/FT"] != "/Sig" or campo["/Subtype"] != "/Widget"
                or not isinstance(campo.raw_get("/T"), pdf.TextStringObject)
                or campo.get("/Type", "/Annot") != "/Annot"
                or campo.raw_get("/V") != valor_sello or campo["/Rect"] != [0, 0, 0, 0]
                or campo["/StructParent"] != clave or raiz_nueva["/ParentTreeNextKey"] != clave + 1
                or not isinstance(campo.raw_get("/P"), pdf.IndirectObject)
                or set(campo) - {"/F", "/FT", "/P", "/Rect", "/StructParent", "/Subtype", "/T", "/Type", "/V"}):
            return ()

        etiqueta = etiqueta_ref.get_object()
        if (type(etiqueta) is not pdf.DictionaryObject or set(etiqueta) != {"/K", "/P", "/Pg", "/S", "/Type"}
                or etiqueta.raw_get("/P").reference != padre_ref
                or etiqueta.raw_get("/Pg") != campo.raw_get("/P")
                or etiqueta["/S"] != "/Form" or etiqueta["/Type"] != "/StructElem"):
            return ()
        objeto = etiqueta.raw_get("/K")
        if (type(objeto) is not pdf.DictionaryObject or set(objeto) != {"/Obj", "/Type"}
                or objeto["/Type"] != "/OBJR" or objeto.raw_get("/Obj").reference != campo_ref):
            return ()

        arbol_anterior = raiz_anterior["/ParentTree"]
        arbol = raiz_nueva["/ParentTree"]
        entradas_anteriores, entradas = arbol_anterior.raw_get("/Nums"), arbol.raw_get("/Nums")
        if (not creada(arbol.container_ref) or type(arbol) is not pdf.DictionaryObject
                or set(arbol_anterior) != {"/Nums"} or set(arbol) != {"/Nums"}
                or not isinstance(entradas_anteriores, pdf.ArrayObject) or not isinstance(entradas, pdf.ArrayObject)):
            return ()
        nums_anteriores, nums = list(entradas_anteriores), list(entradas)
        if (len(nums_anteriores) % 2 or len(nums) != len(nums_anteriores) + 2
                or any(not isinstance(n, pdf.NumberObject) or n >= clave for n in nums_anteriores[::2])
                or nums[-2:] != [clave, etiqueta_ref] or nums[:-2:2] != nums_anteriores[::2]):
            return ()

        copias = []
        for previo, actual in zip(nums_anteriores[1::2], nums[1:-2:2]):
            if previo == actual:
                continue
            # GAUDI copia algunas listas del árbol con idénticas referencias de página.
            lista_anterior, lista_actual = previo.get_object(), actual.get_object()
            if (not creada(actual.reference) or not isinstance(lista_anterior, pdf.ArrayObject)
                    or not isinstance(lista_actual, pdf.ArrayObject) or lista_anterior != lista_actual
                    or any(not isinstance(obj, (pdf.IndirectObject, pdf.NullObject)) for obj in lista_anterior)):
                return ()
            copias.append(ReferenceUpdate(actual.reference))

        ruta_raiz = RawPdfPath("/Root", "/StructTreeRoot")
        return [
            ReferenceUpdate(raiz_anterior.container_ref, Context.from_absolute(anterior, ruta_raiz)),
            ReferenceUpdate(padre_ref, Context.from_absolute(anterior, ruta_raiz + RawPdfPath("/K", 0))),
            ReferenceUpdate(etiqueta_ref.reference),
            ReferenceUpdate(arbol.container_ref),
            *copias,
        ]


def politica_gaudi(sellos):
    base = DEFAULT_DIFF_POLICY
    regla = EtiquetaSelloGaudi(sellos).as_qualified(ModificationLevel.LTA_UPDATES)
    return StandardDiffPolicy([*base.global_rules, regla], base.form_rule)

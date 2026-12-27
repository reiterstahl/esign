fn main() {
    slint_build::compile("ui/ventana.slint").expect("la interfaz tiene errores");
    println!("cargo:rerun-if-changed=recursos");
    println!("cargo:rerun-if-changed=../../windows/firma.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let version = env!("CARGO_PKG_VERSION");
        let macros = [format!("VERSION={version}"), format!("VERSION_NUMERO={},0", version.replace('.', ","))];
        embed_resource::compile("recursos/esign.rc", embed_resource::ParamsMacros(&macros))
            .manifest_required()
            .expect("no se pudieron incluir el icono y el manifiesto");
    }
}

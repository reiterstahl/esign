fn main() {
    // El catálogo es el mismo que lee `src/idioma.rs`, sin el nombre del componente en cada texto.
    let opciones = slint_build::CompilerConfiguration::new()
        .with_bundled_translations("idiomas")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/ventana.slint", opciones).expect("la interfaz tiene errores");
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

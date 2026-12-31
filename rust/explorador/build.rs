fn main() {
    println!("cargo:rerun-if-changed=explorador.rc");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let version = env!("CARGO_PKG_VERSION");
        let macros = [format!("VERSION={version}"), format!("VERSION_NUMERO={},0", version.replace('.', ","))];
        embed_resource::compile("explorador.rc", embed_resource::ParamsMacros(&macros))
            .manifest_required()
            .expect("no se pudieron incluir los datos de la biblioteca");
    }
}

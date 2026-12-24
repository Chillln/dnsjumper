fn main() {
    for path in [
        "resources/dnsjumper.rc",
        "resources/dnsjumper.manifest",
        "resources/dnsjumper.ico",
        "resources/icons/apply.ico",
        "resources/icons/fastest.ico",
        "resources/icons/clear.ico",
        "resources/icons/list.ico",
        "resources/icons/refresh.ico",
        "resources/icons/network.ico",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("resources/dnsjumper.rc", embed_resource::NONE)
            .manifest_required()
            .expect("failed to embed Windows resources");
    }
}

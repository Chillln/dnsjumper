fn main() {
    println!("cargo:rerun-if-changed=resources/dnsjumper.rc");
    println!("cargo:rerun-if-changed=resources/dnsjumper.manifest");
    println!("cargo:rerun-if-changed=resources/dnsjumper.ico");
    println!("cargo:rerun-if-changed=resources/logo.png");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("resources/dnsjumper.rc", embed_resource::NONE)
            .manifest_required()
            .expect("failed to embed Windows resources");
    }
}

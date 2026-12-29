fn main() {
    println!("cargo:rerun-if-changed=../assets/icon.ico");
    println!("cargo:rerun-if-changed=../assets/icon.png");
    println!("cargo:rerun-if-changed=../app/static");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let ico_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("assets")
            .join("icon.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico_path.to_str().expect("valid icon path"));
        res.set("ProductName", "Vvc Remote");
        res.set("FileDescription", "Vvc Remote Desktop Client (Rust v2.1)");
        res.set("LegalCopyright", "Vvc Remote");
        res.compile().expect("Failed to compile Windows icon resource");
    }
}

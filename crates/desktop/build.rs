fn main() {
    println!("cargo:rerun-if-changed=obsidian.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        tauri_winres::WindowsResource::new()
            .set_icon("obsidian.ico")
            .set("ProductName", "GestorMedia")
            .set("FileDescription", "GestorMedia")
            .compile()
            .expect("No se pudo incrustar el icono de GestorMedia");
    }
}

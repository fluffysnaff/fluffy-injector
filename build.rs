fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if std::env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }

    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "Fluffy Injector")
        .set("FileDescription", "Fluffy Injector")
        .set("LegalCopyright", "Copyright (c) fluffysnaff")
        .compile()?;
    Ok(())
}

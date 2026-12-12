fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("../../assets/brand/stkcraft.ico");
    resource.set("FileDescription", "STKCraft");
    resource.set("ProductName", "STKCraft");
    resource.set("CompanyName", "STKCraft contributors");
    resource.set("LegalCopyright", "Copyright (c) STKCraft contributors");
    resource.set("OriginalFilename", "stkcraft.exe");
    resource.set("FileVersion", &version);
    resource.set("ProductVersion", &version);
    if let Err(error) = resource.compile() {
        println!("cargo:warning=Windows version resources were not embedded: {error}");
    }
}

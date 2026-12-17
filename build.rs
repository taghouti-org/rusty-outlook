fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .set("ProductName", "Rusty Outlook")
            .set("FileDescription", "Rusty Outlook mail and calendar")
            .set("OriginalFilename", "rusty-outlook.exe")
            .compile()
            .expect("Could not compile Windows resources");
    }
}

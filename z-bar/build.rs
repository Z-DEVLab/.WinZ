fn main() {
    println!("cargo:rerun-if-changed=res/z-bar.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("res/z-bar.ico")
        .set("ProductName", "Z Bar")
        .set("FileDescription", "Z Bar")
        .set("CompanyName", "WinZ")
        .set("LegalCopyright", "WinZ contributors, GPL-3.0-only");
    if let Err(err) = res.compile() {
        println!("cargo:warning=no icon and version in the exe: {err}");
    }
}

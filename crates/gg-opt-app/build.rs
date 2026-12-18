fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_manifest_file("../../assets/app.manifest");
        res.set("ProductName", "GG-OPT");
        res.set("FileDescription", "GG-OPT Native Windows System Optimizer");
        res.set("LegalCopyright", "Copyright (c) 2026 Bruno Gustavo Prado");
        let _ = res.compile();
    }
}

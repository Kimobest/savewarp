fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "SaveWarp");
        res.set(
            "FileDescription",
            "SaveWarp — Time Machine & Auto-Backup for PC Game Saves",
        );
        res.set("OriginalFilename", "SaveWarp.exe");
        res.set(
            "LegalCopyright",
            "Copyright (c) 2026 Kareem Alaa (MIT License)",
        );
        res.compile()
            .expect("failed to compile Windows icon/version resource");
    }
}

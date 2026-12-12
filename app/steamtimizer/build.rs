//! Windows: embed the icon and version details into steamtimizer.exe (Explorer, the taskbar and shortcuts show them).
//! Uses `winresource`, which also works when cross-compiling with mingw. Does nothing for other targets.

fn main() {
    println!("cargo:rerun-if-changed=../packaging/steamtimizer.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../packaging/steamtimizer.ico")
            .set("ProductName", "Steamtimizer")
            .set("FileDescription", "Steamtimizer: frame generation and scaling for Steam games (unofficial, experimental on Windows)")
            .set("LegalCopyright", "GPL-3.0-only. Not affiliated with Valve, Lossless Scaling or lsfg-vk.");
        res.compile().expect("embedding the icon into steamtimizer.exe");
    }
}

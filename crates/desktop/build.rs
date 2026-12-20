//! Build script: on Windows, put the app's icon into the .exe (Explorer, the Start menu, a pinned
//! taskbar button). Anything that goes wrong here only costs the icon, never the build.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=the .exe has no icon: {e}");
        }
    }
}

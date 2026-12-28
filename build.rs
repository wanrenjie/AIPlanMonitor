fn main() {
    println!("cargo:rerun-if-changed=assets/monitor.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_icon();
    }
}

#[cfg(windows)]
fn embed_windows_icon() {
    winresource::WindowsResource::new()
        .set_icon("assets/monitor.ico")
        .set("ProductName", "AI Plan Monitor")
        .set("FileDescription", "AI Plan Monitor")
        .compile()
        .expect("Failed to embed the Windows application icon");
}

#[cfg(not(windows))]
fn embed_windows_icon() {}

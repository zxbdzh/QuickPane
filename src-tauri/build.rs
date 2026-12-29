fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build();
    // Tauri 默认仅把 resource.lib 链入应用程序；库单测也需要其中的控件清单。
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let out = std::env::var("OUT_DIR").unwrap();
        println!("cargo:rustc-link-search=native={out}");
    }
}

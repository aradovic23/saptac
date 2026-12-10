fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/media_timing.m");
        println!("cargo:rerun-if-changed=src/native_window.m");
        cc::Build::new()
            .file("src/media_timing.m")
            .file("src/native_window.m")
            .flag("-fobjc-arc")
            .compile("media_timing");
        println!("cargo:rustc-link-lib=framework=AVFoundation");
        println!("cargo:rustc-link-lib=framework=CoreMedia");
        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=framework=AppKit");
        println!("cargo:rustc-link-lib=framework=UniformTypeIdentifiers");
    }
    tauri_build::build()
}

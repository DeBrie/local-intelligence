fn main() {
    #[cfg(feature = "vulkan")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rerun-if-changed=src/android_vulkan.c");
        cc::Build::new()
            .file("src/android_vulkan.c")
            .flag("-fvisibility=hidden")
            .compile("li_android_vulkan");
        println!("cargo:rustc-link-lib=dl");
    }
}

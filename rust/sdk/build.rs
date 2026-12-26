fn main() {
    // A linked consumer must follow the packaged library, even when a later
    // Cargo build replaces the original dylib with a different feature set.
    #[cfg(feature = "ffi")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!(
            "cargo:rustc-cdylib-link-arg=-Wl,-install_name,@rpath/liblocal_intelligence_sdk.dylib"
        );
    }
    #[cfg(feature = "node")]
    napi_build::setup();
    #[cfg(feature = "python")]
    pyo3_build_config::add_extension_module_link_args();
}

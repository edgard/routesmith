fn main() {
    if std::env::var_os("CARGO_FEATURE_PREVIEW").is_some()
        && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
    {
        // Give the plain Cargo executable the same identity as the test bundle.
        let root = env!("CARGO_MANIFEST_DIR");
        println!("cargo:rerun-if-changed=Info.plist");
        println!("cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{root}/Info.plist");
    }
}

use std::env;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(model_tests)");
    println!("cargo::rerun-if-env-changed=LOOSETYPE_SHERPA_MODEL_DIR");
    if env::var_os("LOOSETYPE_SHERPA_MODEL_DIR").is_some() {
        println!("cargo::rustc-cfg=model_tests");
    }
    // The library is built against the static C runtime and Rust is not. Linking that one instead
    // keeps this program, and only this one, free of runtime files that Windows may not have.
    if env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo::rustc-link-arg=/NODEFAULTLIB:msvcrt.lib");
        println!("cargo::rustc-link-arg=/DEFAULTLIB:libcmt.lib");
    }
}

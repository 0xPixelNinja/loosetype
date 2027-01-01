use std::env;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(model_tests)");
    println!("cargo::rerun-if-env-changed=LOOSETYPE_SHERPA_MODEL_DIR");
    if env::var_os("LOOSETYPE_SHERPA_MODEL_DIR").is_some() {
        println!("cargo::rustc-cfg=model_tests");
    }
}

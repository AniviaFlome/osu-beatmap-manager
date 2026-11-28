use std::env;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=REALM_CORE_DIR");
    println!("cargo:rerun-if-env-changed=REALM_CORE_SRC_DIR");

    let (include_dir, lib_dir) = if let Ok(dir) = env::var("REALM_CORE_DIR") {
        let base = PathBuf::from(dir);
        (base.join("include"), base.join("lib"))
    } else if let Ok(src_dir) = env::var("REALM_CORE_SRC_DIR") {
        build_from_source(Path::new(&src_dir))
    } else {
        panic!(
            "Neither REALM_CORE_DIR (prebuilt realm-core) nor REALM_CORE_SRC_DIR (realm-core source tree) is set.\n\
             Run inside `nix-shell` (which builds and caches realm-core automatically) or set REALM_CORE_DIR."
        );
    };

    let header = include_dir.join("realm.h");
    assert!(
        header.exists(),
        "Could not find realm.h at {}",
        header.display()
    );

    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=static=realm-ffi-static");
    println!("cargo:rustc-link-lib=static=realm-object-store");
    println!("cargo:rustc-link-lib=static=realm-parser");
    println!("cargo:rustc-link-lib=static=realm");

    // Link C++ standard library and system libs required by realm-core
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    match target_os.as_str() {
        "macos" | "ios" => println!("cargo:rustc-link-lib=c++"),
        "linux" => {
            println!("cargo:rustc-link-lib=stdc++");
            println!("cargo:rustc-link-lib=z");
            println!("cargo:rustc-link-lib=pthread");
            println!("cargo:rustc-link-lib=m");
        }
        _ => {}
    }

    let bindings = bindgen::Builder::default()
        .header(header.to_string_lossy())
        .clang_arg(format!("-I{}", include_dir.display()))
        .clang_arg("-DRLM_NO_DLLIMPORT")
        .allowlist_function("realm_.*")
        .allowlist_type("realm_.*")
        .allowlist_var("RLM_.*")
        .derive_default(true)
        .generate()
        .expect("Failed to generate bindgen bindings for realm.h");

    let out_path = PathBuf::from(env::var("OUT_DIR").unwrap());
    bindings
        .write_to_file(out_path.join("bindings.rs"))
        .expect("Failed to write bindings.rs");
}

fn build_from_source(src_dir: &Path) -> (PathBuf, PathBuf) {
    let dst = cmake::Config::new(src_dir)
        .define("REALM_BUILD_LIB_ONLY", "ON")
        .define("REALM_ENABLE_SYNC", "OFF")
        .define("REALM_ENABLE_ENCRYPTION", "OFF")
        .define("REALM_NO_TESTS", "ON")
        .build_target("RealmFFIStatic")
        .build();

    let build_dir = dst.join("build");
    let lib_dir = dst.join("lib");
    std::fs::create_dir_all(&lib_dir).expect("Failed to create lib dir");

    for candidate in [
        build_dir.join("src/realm/object-store/c_api/librealm-ffi-static.a"),
        build_dir.join("src/realm/object-store/librealm-object-store.a"),
        build_dir.join("src/realm/parser/librealm-parser.a"),
        build_dir.join("src/realm/librealm.a"),
    ] {
        if candidate.exists() {
            let dest = lib_dir.join(candidate.file_name().unwrap());
            std::fs::copy(&candidate, &dest).expect("Failed to copy realm static lib");
        }
    }

    (src_dir.join("src"), lib_dir)
}

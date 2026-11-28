{ pkgs ? import <nixpkgs> {} }:

let
  realm-core = pkgs.stdenv.mkDerivation rec {
    pname = "realm-core";
    version = "14.14.0";

    src = pkgs.fetchFromGitHub {
      owner = "realm";
      repo = "realm-core";
      rev = "v${version}";
      fetchSubmodules = true;
      hash = "sha256-DlqOwQ53e/2eC0iO1IWprNtpVTBFZFgdoMbZIYZ6suo=";
    };

    nativeBuildInputs = with pkgs; [
      cmake
      ninja
      python3
    ];

    buildInputs = with pkgs; [
      zlib
    ];

    cmakeFlags = [
      "-DREALM_BUILD_LIB_ONLY=ON"
      "-DREALM_ENABLE_SYNC=OFF"
      "-DREALM_ENABLE_ENCRYPTION=OFF"
      "-DREALM_NO_TESTS=ON"
      "-DCMAKE_BUILD_TYPE=Release"
    ];

    ninjaFlags = [ "RealmFFIStatic" ];

    installPhase = ''
      runHook preInstall
      mkdir -p $out/include/realm $out/lib
      cp $src/src/realm.h $out/include/
      cp $src/src/realm/error_codes.h $out/include/realm/
      cp src/realm/object-store/c_api/librealm-ffi-static.a $out/lib/
      cp src/realm/object-store/librealm-object-store.a $out/lib/
      cp src/realm/parser/librealm-parser.a $out/lib/
      cp src/realm/librealm.a $out/lib/
      runHook postInstall
    '';
  };
in
pkgs.mkShell {
  packages = with pkgs; [
    rustc
    cargo
    rustfmt
    clippy
    cmake
    ninja
    pkg-config
    zlib
  ];

  LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
  REALM_CORE_DIR = "${realm-core}";

  shellHook = ''
    echo "Rust + realm-core (${realm-core.version}) dev shell ready."
    echo "Run 'cargo run -- export' or 'cargo build --release'."
  '';
}

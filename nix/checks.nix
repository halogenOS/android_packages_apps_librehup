# SPDX-License-Identifier: GPL-3.0-only
{
  advisory-db,
  lavashell,
  nixpkgs,
  system,
}:
let
  pkgs = nixpkgs.legacyPackages.${system};
  src = ../.;
  # cargo-deny's default advisory database, which deny.toml does not replace.
  advisoryDatabaseUrl = "https://github.com/rustsec/advisory-db";
  prepareAdvisoryDatabase = pkgs.rustPlatform.buildRustPackage {
    pname = "librehup-prepare-advisory-database";
    version = "0.1.0";
    inherit src;
    cargoLock = import ./cargo-lock.nix;
    cargoBuildFlags = [
      "--package"
      "librehup-prepare-advisory-database"
    ];
    doCheck = false;
  };
in
{
  format =
    pkgs.runCommand "librehup-format"
      {
        nativeBuildInputs = [
          pkgs.cargo
          pkgs.nixfmt
          pkgs.rustfmt
        ];
      }
      ''
        cp -r ${src} source
        chmod -R u+w source
        cd source
        cargo fmt --all -- --check
        find . -name '*.nix' -print0 | xargs -0 nixfmt --check
        mkdir -p $out
      '';

  lint =
    pkgs.runCommand "librehup-lint"
      {
        nativeBuildInputs = [
          pkgs.deadnix
          pkgs.statix
        ];
      }
      ''
        cp -r ${src} source
        chmod -R u+w source
        cd source
        find . -name '*.nix' -print0 | xargs -0 deadnix --fail
        statix check .
        mkdir -p $out
      '';

  dependency-policy =
    let
      cargoDeps = pkgs.rustPlatform.importCargoLock (import ./cargo-lock.nix);
    in
    pkgs.runCommand "librehup-dependency-policy"
      {
        inherit cargoDeps;
        nativeBuildInputs = [
          pkgs.cargo
          pkgs.cargo-deny
          prepareAdvisoryDatabase
        ];
      }
      ''
        cp -r ${src} source
        chmod -R u+w source
        cd source
        ln -s ${cargoDeps} cargo-vendor-dir
        mkdir .cargo
        cp ${cargoDeps}/.cargo/config.toml .cargo/config.toml
        export CARGO_HOME=$PWD/cargo-home
        librehup-prepare-advisory-database ${advisoryDatabaseUrl} ${advisory-db} \
          "$CARGO_HOME/advisory-dbs"
        cargo deny --offline --locked check licenses
        cargo deny --offline --locked check --allow index-failure advisories
        mkdir -p $out
      '';

  rust = pkgs.rustPlatform.buildRustPackage {
    pname = "librehup-rust-check";
    version = "0.1.0";
    inherit src;
    inherit (import ./cargo-vendor.nix { inherit lavashell pkgs; }) cargoDeps;
    inherit (import ./lucide.nix { inherit (pkgs) lib; }) LAVASHELL_LUCIDE;
    inherit (import ./lavashell-assets.nix { inherit lavashell pkgs; })
      LAVASHELL_LATINIME
      LAVASHELL_UNICODE_NAME_ALIASES
      ;
    nativeBuildInputs = [
      pkgs.clippy
      pkgs.pkg-config
    ];
    buildInputs = [ pkgs.fontconfig ];

    buildPhase = ''
      runHook preBuild
      cargo clippy --workspace --all-targets --locked --offline -- -D warnings
      runHook postBuild
    '';

    checkPhase = ''
      runHook preCheck
      cargo test --workspace --locked --offline
      runHook postCheck
    '';

    installPhase = ''
      mkdir -p $out
    '';
  };
}

# SPDX-License-Identifier: GPL-3.0-only
{ aosp }:
let
  inherit (aosp) pkgs;
  inherit (pkgs) lib;
  variants = builtins.attrValues aosp.variants;
in
pkgs.stdenv.mkDerivation (
  aosp.cargoEnvironment
  // import ./lucide.nix { inherit lib; }
  // {
    pname = "librehup-aosp-lint";
    version = "0.1.0";
    src = ../.;
    nativeBuildInputs = [ aosp.rust ];
    strictDeps = true;

    configurePhase = aosp.cargoConfigurePhase;

    buildPhase = ''
      runHook preBuild
      ${aosp.forEachTarget (
        target:
        lib.concatMapStrings (variant: ''
          cargo clippy --workspace --all-targets --locked --offline --target ${target} \
            ${aosp.cargoFeatureFlags variant.features} -- -D warnings
        '') variants
      )}
      runHook postBuild
    '';

    installPhase = ''
      mkdir -p $out
    '';
  }
)

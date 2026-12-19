# SPDX-License-Identifier: GPL-3.0-only
{ aosp }:
let
  inherit (aosp) abis pkgs vendoredCrates;
  inherit (pkgs) lib;
  inherit (lib.importTOML ../deny.toml) licenses;
  aboutConfig = pkgs.writeText "librehup-about.toml" (
    ''
      accepted = ${builtins.toJSON licenses.allow}
      ignore-build-dependencies = true
      ignore-dev-dependencies = true
      private = { ignore = true }
    ''
    + lib.concatMapStrings (exception: ''

      [${exception.crate}]
      accepted = ${builtins.toJSON exception.allow}
    '') licenses.exceptions
  );
  template = pkgs.writeText "librehup-notices.hbs" ''
    {{#each licenses}}
    {{name}}
    {{#each used_by}}
    {{crate.name}} {{crate.version}}
    {{/each}}

    {{{text}}}

    {{/each}}
  '';
in
pkgs.stdenv.mkDerivation {
  name = "librehup-rust-notices";
  src = ../.;
  cargoDeps = vendoredCrates;
  nativeBuildInputs = [
    aosp.rust
    pkgs.cargo-about
    pkgs.rustPlatform.cargoSetupHook
  ];
  dontConfigure = true;
  dontBuild = true;
  dontFixup = true;
  installPhase = ''
    cargo about generate --frozen --fail --target ${abis.arm64-v8a} \
      --config ${aboutConfig} --manifest-path crates/librehup/Cargo.toml \
      --output-file "$out" ${template}
  '';
}

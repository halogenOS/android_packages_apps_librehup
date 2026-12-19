# SPDX-License-Identifier: GPL-3.0-only
{
  lavashell,
  nixpkgs,
  system,
}:
let
  pkgs = nixpkgs.legacyPackages.${system};
in
pkgs.mkShell {
  inherit (import ./lavashell-assets.nix { inherit lavashell pkgs; })
    LAVASHELL_LATINIME
    LAVASHELL_UNICODE_NAME_ALIASES
    ;
  packages = [
    pkgs.cargo
    pkgs.cargo-deny
    pkgs.clippy
    pkgs.deadnix
    pkgs.fontconfig
    pkgs.nixfmt
    pkgs.pkg-config
    pkgs.rustc
    pkgs.rustfmt
    pkgs.statix
  ];
}

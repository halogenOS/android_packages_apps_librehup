# SPDX-License-Identifier: GPL-3.0-only
{ nixpkgs, system }:
let
  pkgs = nixpkgs.legacyPackages.${system};
  dependency-yanks = pkgs.writeShellApplication {
    name = "librehup-dependency-yanks";
    runtimeInputs = [
      pkgs.cargo
      pkgs.cargo-deny
    ];
    text = ''
      cargo deny --locked check advisories
    '';
  };
in
{
  dependency-yanks = {
    type = "app";
    program = "${dependency-yanks}/bin/librehup-dependency-yanks";
  };
}

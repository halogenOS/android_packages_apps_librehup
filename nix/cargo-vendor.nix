# SPDX-FileCopyrightText: The halogenOS Project
# SPDX-License-Identifier: GPL-3.0-only
{ lavashell, pkgs }:
let
  inherit (pkgs) lib;
  vendoredCrates = pkgs.rustPlatform.importCargoLock (import ./cargo-lock.nix);
  lavashellDependency = (lib.importTOML ../Cargo.toml).workspace.dependencies.lavashell;
  lavashellCrates = builtins.filter (
    package: lib.hasPrefix "git+${lavashellDependency.git}?" (package.source or "")
  ) (lib.importTOML ../Cargo.lock).package;
  # The build scripts of lavashell read the manifests of the whole lavashell workspace, while
  # importCargoLock vendors only the crates in Cargo.lock and keeps their paths to each other
  # relative to the root of that workspace (crates/<name>).
  cargoDeps =
    assert lib.assertMsg (
      lavashell.rev == lavashellDependency.rev
    ) "The lavashell flake input and the lavashell dependency in Cargo.toml need the same revision.";
    pkgs.runCommand "cargo-vendor-dir" { } (
      ''
        cp -R --no-dereference ${vendoredCrates} "$out"
        chmod -R u+w "$out"
        cp ${lavashell}/Cargo.toml "$out/Cargo.toml"
        ln -s ${lavashell}/crates "$out/crates"
      ''
      + lib.concatMapStrings (
        package:
        let
          directory = "${package.name}-${package.version}";
        in
        ''
          rm "$out/${directory}"
          cp -R ${vendoredCrates}/${directory}/. "$out/${directory}"
          chmod -R u+w "$out/${directory}"
          ln -s ../crates "$out/${directory}/crates"
        ''
      ) lavashellCrates
    );
in
{
  inherit cargoDeps vendoredCrates;
}

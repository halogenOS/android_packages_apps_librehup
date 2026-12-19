# SPDX-License-Identifier: GPL-3.0-only
{
  description = "librehup application, development environment and checks";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay/6ecf534a7c16e7c969f26838fdd8c93597ae93f3";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    advisory-db = {
      url = "github:rustsec/advisory-db";
      flake = false;
    };
    lavashell = {
      url = "github:xdevs23/lavashell/5a251aedbe1dfaf8d46081a5fc4d2dd7efd30d1c";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      advisory-db,
      lavashell,
      nixpkgs,
      rust-overlay,
      ...
    }:
    let
      systems = [
        "aarch64-linux"
        "x86_64-linux"
      ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
      aospSystem = "x86_64-linux";
      aosp = import ./nix/aosp.nix {
        inherit lavashell nixpkgs rust-overlay;
        system = aospSystem;
      };
      inherit (aosp) projectedAppContract;
      buildApk =
        variant:
        import ./nix/apk.nix {
          inherit
            aosp
            lavashell
            projectedAppContract
            variant
            ;
        };
      apk = buildApk aosp.variants.release;
      apk-bench = buildApk aosp.variants.receiverBench;
    in
    {
      packages.${aospSystem} = {
        inherit apk apk-bench;
        projected-app-contract = projectedAppContract;
      };

      apps = forAllSystems (
        system:
        import ./nix/apps.nix { inherit nixpkgs system; }
        // nixpkgs.lib.optionalAttrs (system == aospSystem) {
          sign-apk = {
            type = "app";
            program = "${import ./nix/sign-apk.nix { inherit aosp; }}/bin/librehup-sign-apk";
            meta.description = "Sign an APK with a key and a certificate: <key.pem> <certificate.pem> <input.apk> <output.apk>";
          };
        }
      );

      checks = forAllSystems (
        system:
        import ./nix/checks.nix {
          inherit
            advisory-db
            lavashell
            nixpkgs
            system
            ;
        }
        // nixpkgs.lib.optionalAttrs (system == aospSystem) {
          inherit apk apk-bench;
          aosp-lint = import ./nix/aosp-lint.nix { inherit aosp; };
          projected-app-contract = projectedAppContract;
        }
      );

      devShells = forAllSystems (
        system:
        {
          default = import ./nix/dev-shell.nix { inherit lavashell nixpkgs system; };
        }
        // nixpkgs.lib.optionalAttrs (system == aospSystem) {
          aosp = import ./nix/aosp-shell.nix { inherit aosp; };
        }
      );
    };
}

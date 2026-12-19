# SPDX-License-Identifier: GPL-3.0-only
{ aosp }:
aosp.pkgs.mkShell (
  aosp.cargoEnvironment
  // {
    packages = [ aosp.rust ];
  }
)

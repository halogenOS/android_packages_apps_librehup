# SPDX-FileCopyrightText: The halogenOS Project
# SPDX-License-Identifier: GPL-3.0-only
{ apiLevel, pkgs }:
import ./prebuilts-sdk.nix { inherit pkgs; } {
  name = "aosp-system-stubs-${toString apiLevel}.jar";
  path = "${toString apiLevel}/system/android.jar";
  hash = "sha256-klqZWDbN84bvmpccHGe11JGne66bCuSFdzqJigMhHkg=";
}

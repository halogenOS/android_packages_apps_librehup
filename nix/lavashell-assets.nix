# SPDX-FileCopyrightText: The halogenOS Project
# SPDX-License-Identifier: GPL-3.0-only
{ lavashell, pkgs }:
{
  inherit ((import "${lavashell}/nix/assets.nix" { inherit pkgs; }).environment)
    LAVASHELL_LATINIME
    LAVASHELL_UNICODE_NAME_ALIASES
    ;
}

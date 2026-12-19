# SPDX-License-Identifier: GPL-3.0-only
{ lib }:
let
  checkout = builtins.getEnv "LAVASHELL_LUCIDE";
  root = /. + checkout;
in
{
  LAVASHELL_LUCIDE =
    if lib.hasPrefix "/" checkout then
      lib.fileset.toSource {
        inherit root;
        fileset = lib.fileset.unions [
          (root + "/LICENSE")
          (lib.fileset.fileFilter (file: file.hasExt "svg") (root + "/icons"))
        ];
      }
    else
      throw "Set LAVASHELL_LUCIDE to the absolute path of external/lucide-icons and pass --impure";
}

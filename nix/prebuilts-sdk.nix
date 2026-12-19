# SPDX-FileCopyrightText: The halogenOS Project
# SPDX-License-Identifier: GPL-3.0-only
{ pkgs }:
let
  commit = "0f07e8d60ab0aba46129e427101f96ba459a95c1";
in
{
  path,
  hash,
  name ? baseNameOf path,
}:
pkgs.fetchurl {
  inherit name hash;
  # Gitiles hands out a single file only as base64 text.
  url = "https://android.googlesource.com/platform/prebuilts/sdk/+/${commit}/${path}?format=TEXT";
  downloadToTemp = true;
  postFetch = ''base64 --decode < "$downloadedFile" > "$out"'';
}

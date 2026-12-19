# SPDX-License-Identifier: GPL-3.0-only
{ aosp }:
aosp.pkgs.writeShellApplication {
  name = "librehup-sign-apk";
  runtimeInputs = [ aosp.pkgs.openssl ];
  text = ''
    if [ "$#" -ne 4 ]; then
      echo "usage: librehup-sign-apk <key.pem> <certificate.pem> <input.apk> <output.apk>" >&2
      exit 64
    fi
    key=$(mktemp)
    trap 'rm -f "$key"' EXIT
    openssl pkcs8 -topk8 -nocrypt -outform DER -in "$1" -out "$key"
    ${aosp.buildTools}/apksigner sign --key "$key" --cert "$2" --out "$4" "$3"
  '';
}

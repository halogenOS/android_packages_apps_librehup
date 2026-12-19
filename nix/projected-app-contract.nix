# SPDX-License-Identifier: GPL-3.0-only
{ aosp }:
let
  inherit (aosp)
    platformJar
    buildTools
    frameworkAidl
    minimumApiLevel
    pkgs
    ;
in
pkgs.stdenv.mkDerivation {
  pname = "librehup-projected-app-contract";
  version = "0.1.0";
  src = ../aosp/projected-app-contract;
  nativeBuildInputs = [ pkgs.jdk21 ];
  strictDeps = true;

  buildPhase = ''
    runHook preBuild
    find src/main/aidl -name '*.aidl' -print0 \
      | sort -z \
      | xargs -0 ${buildTools}/aidl --lang=java --omit_invocation \
        --min_sdk_version=${toString minimumApiLevel} \
        --preprocessed=${frameworkAidl} \
        --include=src/main/aidl --out=java
    find java -name '*.java' -print0 \
      | sort -z \
      | xargs -0 javac -Xlint:all -Werror -classpath ${platformJar} -d classes
    jar --create --file contract.jar -C classes .
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    install -Dm644 contract.jar $out/contract.jar
    runHook postInstall
  '';
}

# SPDX-License-Identifier: GPL-3.0-only
{
  aosp,
  lavashell,
  projectedAppContract,
  variant,
}:
let
  inherit (aosp)
    abis
    platformJar
    buildTools
    minimumApiLevel
    pkgs
    systemStubsJar
    ;
  inherit (pkgs) lib;
  contractJar = "${projectedAppContract}/contract.jar";
  rustNotices = import ./notices.nix { inherit aosp; };
  lucide = import ./lucide.nix { inherit lib; };
  labelOverlay = pkgs.linkFarm "${variant.name}-label" {
    "values/strings.xml" = (pkgs.formats.xml { }).generate "strings.xml" {
      resources.string = {
        "@name" = "app_name";
        "@translatable" = "false";
        "#text" = variant.name;
      };
    };
  };
  hasOwnLabel = variant.name != aosp.variants.release.name;
in
pkgs.stdenv.mkDerivation (
  aosp.cargoEnvironment
  // lucide
  // {
    pname = "${variant.name}-apk";
    version = "0.1.0";
    src = ../.;
    nativeBuildInputs = [
      aosp.rust
      pkgs.jdk21
      pkgs.kotlin
      pkgs.zip
    ];
    JAVA_HOME = "${pkgs.jdk21}/lib/openjdk";
    dontFixup = true;
    strictDeps = true;

    configurePhase = aosp.cargoConfigurePhase;

    buildPhase = ''
      runHook preBuild
      ${aosp.forEachTarget (target: ''
        cargo build --package librehup --release --locked --offline \
          --target ${target} ${aosp.cargoFeatureFlags variant.features}
      '')}

      mkdir package
      ${lib.concatMapStringsSep "\n" (abi: ''
        install -Dm755 target/${abis.${abi}}/release/liblibrehup.so \
          package/lib/${abi}/liblibrehup.so
      '') (builtins.attrNames abis)}

      java -cp ${contractJar}:${platformJar} nix/ManifestMatchesContract.java \
        aosp/app/src/main/AndroidManifest.xml ${toString minimumApiLevel}
      ${buildTools}/aapt2 compile --dir aosp/app/src/main/res -o compiled.zip
      ${lib.optionalString hasOwnLabel ''
        ${buildTools}/aapt2 compile --dir ${labelOverlay} -o label.zip
      ''}
      ${buildTools}/aapt2 link -o unsigned.apk -I ${platformJar} \
        --manifest aosp/app/src/main/AndroidManifest.xml --java resource-ids \
        --min-sdk-version ${toString minimumApiLevel} \
        --target-sdk-version ${toString minimumApiLevel} compiled.zip \
        ${lib.optionalString hasOwnLabel "-R label.zip"}
      find resource-ids -name '*.java' -print0 \
        | sort -z \
        | xargs -0 javac -Werror --release 17 -d resource-classes
      jar --create --date=1980-01-01T00:00:02Z --file resource-classes.jar -C resource-classes .

      find aosp/app/src/main/kotlin -name '*.kt' -print0 \
        | sort -z \
        | xargs -0 kotlinc -Werror \
          -classpath ${systemStubsJar}:${contractJar}:resource-classes -d classes.jar
      ${pkgs.jdk21}/bin/java -cp ${buildTools}/lib/d8.jar com.android.tools.r8.R8 \
        --release --min-api ${toString minimumApiLevel} \
        --lib ${systemStubsJar} --lib ${pkgs.kotlin}/lib/annotations-13.0.jar \
        --pg-conf aosp/r8-rules.pro --output package \
        classes.jar resource-classes.jar ${contractJar} ${pkgs.kotlin}/lib/kotlin-stdlib.jar
      install -Dm644 ${pkgs.kotlin}/license/LICENSE.txt \
        package/assets/licenses/kotlin/LICENSE.txt
      install -Dm644 ${pkgs.kotlin}/license/NOTICE.txt \
        package/assets/licenses/kotlin/NOTICE.txt
      install -Dm644 ${pkgs.kotlin}/license/COPYRIGHT.txt \
        package/assets/licenses/kotlin/COPYRIGHT.txt
      install -Dm444 ${lavashell}/COPYING \
        package/assets/licenses/lavashell/COPYING
      install -Dm444 ${lucide.LAVASHELL_LUCIDE}/LICENSE \
        package/assets/licenses/lucide/LICENSE
      install -Dm444 ${aosp.cargoEnvironment.LAVASHELL_LATINIME}/NOTICE \
        package/assets/licenses/latinime/NOTICE
      install -Dm444 ${rustNotices} package/assets/licenses/rust-crates.txt
      find package -exec touch --no-dereference --date=@"$SOURCE_DATE_EPOCH" {} +
      (cd package && zip -q -0 -X -r "$OLDPWD/unsigned.apk" ./*.dex lib assets)

      ${buildTools}/zipalign -f -P 16 4 unsigned.apk aligned.apk
      runHook postBuild
    '';

    installPhase = ''
      runHook preInstall
      install -Dm644 aligned.apk $out/${variant.name}-unsigned.apk
      runHook postInstall
    '';
  }
)

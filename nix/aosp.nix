# SPDX-License-Identifier: GPL-3.0-only
{
  lavashell,
  nixpkgs,
  rust-overlay,
  system,
}:
let
  pkgs = import nixpkgs {
    inherit system;
    overlays = [ rust-overlay.overlays.default ];
    config = {
      allowUnfree = true;
      android_sdk.accept_license = true;
    };
  };
  inherit (pkgs) lib;
  minimumApiLevel = 36;
  buildToolsVersion = "37.0.0";
  abis = {
    arm64-v8a = "aarch64-linux-android";
    x86_64 = "x86_64-linux-android";
  };
  targets = builtins.attrValues abis;
  sdk = pkgs.androidenv.composeAndroidPackages {
    platformVersions = [ (toString minimumApiLevel) ];
    buildToolsVersions = [ buildToolsVersion ];
    includeNDK = true;
  };
  sdkPath = "/libexec/android-sdk";
  sdkRoot = "${sdk.androidsdk}${sdkPath}";
  platformDirectory = "${sdkRoot}/platforms/android-${toString minimumApiLevel}";
  platformJar = "${platformDirectory}/android.jar";
  systemStubsJar = import ./system-stubs.nix {
    inherit pkgs;
    apiLevel = minimumApiLevel;
  };
  inherit (import ./cargo-vendor.nix { inherit lavashell pkgs; }) cargoDeps vendoredCrates;
  ndkPath = "${sdkPath}/ndk-bundle";
  ndkRoot = "${sdk.androidsdk}${ndkPath}";
  ndkLlvm = "${ndkRoot}/toolchains/llvm/prebuilt/linux-x86_64";
  ndkToolchain = "${ndkLlvm}/bin";
  buildTools = "${sdkRoot}/build-tools/${buildToolsVersion}";
  frameworkAidl = "${platformDirectory}/framework.aidl";
  aosp = {
    inherit
      abis
      buildTools
      cargoDeps
      frameworkAidl
      minimumApiLevel
      pkgs
      platformJar
      systemStubsJar
      targets
      vendoredCrates
      ;
  };
  projectedAppContract = import ./projected-app-contract.nix { inherit aosp; };
  targetEnvironment =
    target:
    let
      variable = lib.toUpper (builtins.replaceStrings [ "-" ] [ "_" ] target);
      ccVariable = builtins.replaceStrings [ "-" ] [ "_" ] target;
      clang = "${target}${toString minimumApiLevel}-clang";
    in
    {
      "CARGO_TARGET_${variable}_LINKER" = "${ndkToolchain}/${clang}";
      "CARGO_TARGET_${variable}_RUSTFLAGS" = "-C link-arg=-Wl,-z,max-page-size=16384";
      "CC_${ccVariable}" = "${ndkToolchain}/${clang}";
      "CXX_${ccVariable}" = "${ndkToolchain}/${clang}++";
      "AR_${ccVariable}" = "${ndkToolchain}/llvm-ar";
    };
in
aosp
// {
  inherit projectedAppContract;
  variants = {
    release = {
      name = "librehup";
      features = [ ];
    };
    receiverBench = {
      name = "librehup-bench";
      features = [ "librehup/receiver-bench" ];
    };
  };
  cargoFeatureFlags = features: lib.escapeShellArgs (map (feature: "--features=${feature}") features);
  rust = pkgs.rust-bin.stable.${pkgs.rustc.version}.minimal.override {
    extensions = [ "clippy" ];
    inherit targets;
  };
  cargoEnvironment = lib.foldl' (environment: target: environment // targetEnvironment target) (
    import ./lavashell-assets.nix { inherit lavashell pkgs; }
    // {
      LIBREHUP_AOSP_PLATFORM_JAR = platformJar;
      LIBREHUP_AOSP_SYSTEM_STUBS_JAR = "${systemStubsJar}";
      LIBREHUP_PROJECTED_APP_CONTRACT = "${projectedAppContract}/contract.jar";
    }
  ) targets;
  forEachTarget = command: lib.concatMapStringsSep "\n" command targets;
  cargoConfigurePhase = ''
    runHook preConfigure
    export CARGO_HOME="$TMPDIR/cargo-home"
    mkdir -p "$CARGO_HOME" .cargo
    ln -s ${cargoDeps} cargo-vendor-dir
    cp ${cargoDeps}/.cargo/config.toml .cargo/config.toml
    runHook postConfigure
  '';
}

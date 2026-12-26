# Runs Clippy on the code for Windows, from other systems.
{
  writeShellApplication,
  cargo,
  clippy,
  rustc,
  pkgsCross,
}:

let
  windows = pkgsCross.mingw-msvcrt-x86_64;
  sysroot = windows.buildPackages.rustc.unwrapped;
  cc = windows.stdenv.cc;
in
writeShellApplication {
  name = "clippy-windows";
  runtimeInputs = [
    cargo
    clippy
    rustc
  ];
  text = ''
    # Clippy finds the standard library with `$SYSROOT`, and rustc with the flag.
    export SYSROOT=${sysroot}
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="--sysroot ${sysroot}"
    export CC_x86_64_pc_windows_gnu=${cc}/bin/${cc.targetPrefix}cc
    export AR_x86_64_pc_windows_gnu=${cc.bintools}/bin/${cc.targetPrefix}ar
    exec cargo clippy --locked --target x86_64-pc-windows-gnu "$@"
  '';
}

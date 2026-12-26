{
  description = "Toolchain to build tj for WASI";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    # The rustc of Nixpkgs has no standard library for WASI.
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      inherit (nixpkgs) lib;
      forAllSystems =
        f:
        lib.genAttrs lib.systems.flakeExposed (
          system: f (nixpkgs.legacyPackages.${system}.extend rust-overlay.overlays.default)
        );
    in
    {
      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShellNoCC {
          packages = [
            pkgs.binaryen
            pkgs.bun
            pkgs.just
            pkgs.resvg
            (pkgs.rust-bin.stable.latest.minimal.override { targets = [ "wasm32-wasip1" ]; })
          ];
          FONTS = "${pkgs.jetbrains-mono}/share/fonts";
        };
      });
    };
}

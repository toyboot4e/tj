{
  description = "Command line tools for competitive programming";

  nixConfig = {
    extra-substituters = [ "https://tj.cachix.org" ];
    extra-trusted-public-keys = [ "tj.cachix.org-1:WOs8N8itsIfFxyuLB2cseHM0UqM0D2HtKDDpVgH0onY=" ];
  };

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;
      forAllSystems =
        f: lib.genAttrs lib.systems.flakeExposed (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: {
        default = pkgs.callPackage ./package.nix { };
        # This is not in the dev shell, as the toolchain takes over 1 GB.
        clippy-windows = pkgs.callPackage ./clippy-windows.nix { };
      });

      checks = forAllSystems (pkgs: {
        inherit (self.packages.${pkgs.stdenv.hostPlatform.system}) default;
        # Release builds are slow, and optimize all the crates again for the tests.
        tests =
          (self.packages.${pkgs.stdenv.hostPlatform.system}.default.override { doCheck = true; })
          .overrideAttrs
            {
              cargoBuildType = "debug";
              cargoCheckType = "debug";
            };
      });

      devShells = forAllSystems (
        pkgs:
        let
          mbx = pkgs.callPackage ./mbx.nix { };
          hasMbx = lib.meta.availableOn pkgs.stdenv.hostPlatform mbx;
        in
        {
          default = pkgs.mkShell {
            packages =
              with pkgs;
              [
                actionlint
                ast-grep
                biome
                bun
                cargo
                cargo-deny
                cargo-edit
                cargo-mutants
                clippy
                gh-actions-lock
                hk
                mdsh
                nixfmt
                ruff
                rust-analyzer
                rustc
                rustfmt
                ty
                zizmor
              ]
              ++ lib.optional hasMbx mbx;
            # Plain `cargo` goes through mbx, to share builds between worktrees.
            shellHook = lib.optionalString hasMbx ''
              export PATH="${mbx}/libexec/mbx:$PATH"
            '';
          };
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt-tree);
    };
}

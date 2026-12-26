{
  description = "Compare tj with oj-verify on a small library";

  inputs = {
    tj.url = "path:..";
    nixpkgs.follows = "tj/nixpkgs";
  };

  outputs =
    {
      self,
      nixpkgs,
      tj,
    }:
    let
      inherit (nixpkgs) lib;
      forAllSystems =
        f: lib.genAttrs lib.systems.flakeExposed (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: {
        oj-verify = pkgs.online-judge-verify-helper.overridePythonAttrs (old: {
          # Recent versions of setuptools don't have `pkg_resources`.
          postPatch = (old.postPatch or "") + ''
            sed -i -E \
              -e 's/^import pkg_resources$/import importlib.resources/' \
              -e 's/pkg_resources\.resource_string\((\w+), (\w+)\)/importlib.resources.files(\1).joinpath(\2).read_bytes()/' \
              onlinejudge_verify/documentation/{build,main}.py
          '';
          # One of the tests fails on macOS, as the compiler lists a file of the SDK too.
          doCheck = false;
        });
        tj = tj.packages.${pkgs.stdenv.hostPlatform.system}.default;
      });

      devShells = forAllSystems (pkgs: {
        default =
          let
            inherit (self.packages.${pkgs.stdenv.hostPlatform.system}) oj-verify tj;
            inherit (pkgs.python3Packages) python toPythonModule;
          in
          pkgs.mkShell {
            # To build `tj` from the working tree.
            inputsFrom = [ tj ];
            packages = [
              (python.withPackages (_: [ (toPythonModule oj-verify) ]))
              pkgs.bun
              pkgs.git
              pkgs.hyperfine
              pkgs.just
              tj
            ];
          };
      });
    };
}

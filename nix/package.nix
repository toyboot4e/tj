{
  lib,
  craneLib,
  makeWrapper,
  git,
}:

let
  cargoToml = lib.importTOML ../Cargo.toml;

  common = {
    pname = cargoToml.package.name;
    inherit (cargoToml.package) version;

    src = lib.fileset.toSource {
      root = ../.;
      fileset = lib.fileset.unions [
        ../Cargo.lock
        ../Cargo.toml
        ../demo
        ../src
        ../tests
        (lib.fileset.fileFilter (file: file.hasExt "rs") ../tools)
      ];
    };

    strictDeps = true;
  };

  # The dependencies are apart, so that changes of the code don't build them again.
  buildDeps =
    args: command:
    craneLib.buildDepsOnly (
      common
      // args
      // {
        buildPhaseCargoCommand = "cargoWithProfile ${command} --locked";
        doCheck = false;
      }
    );

  # Release builds are slow, and optimize all the crates again for the tests.
  debug.CARGO_PROFILE = "dev";
in
craneLib.buildPackage (
  common
  // {
    cargoArtifacts = buildDeps { } "build";

    nativeBuildInputs = [ makeWrapper ];

    # Users build this too, so only the checks of the flake run the tests.
    doCheck = false;

    postInstall = ''
      wrapProgram $out/bin/tj \
        --set-default TJ_GIT ${lib.getExe git}
    '';

    passthru.tests.cargo = craneLib.cargoTest (
      common
      // debug
      // {
        cargoArtifacts = buildDeps debug "test --no-run";

        # The tests listen on localhost.
        __darwinAllowLocalNetworking = true;
      }
    );

    meta = {
      inherit (cargoToml.package) description;
      license = lib.licenses.cc0;
      mainProgram = "tj";
    };
  }
)

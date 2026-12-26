{
  lib,
  rustPlatform,
  makeWrapper,
  pkg-config,
  aws-lc,
  git,
  doCheck ? false,
}:

let
  cargoToml = lib.importTOML ./Cargo.toml;
in
rustPlatform.buildRustPackage {
  pname = cargoToml.package.name;
  inherit (cargoToml.package) version;

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./Cargo.lock
      ./Cargo.toml
      ./demo
      ./src
      ./tests
      (lib.fileset.fileFilter (file: file.hasExt "rs") ./tools)
    ];
  };

  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [
    makeWrapper
    pkg-config
  ];

  buildInputs = [ aws-lc ];

  # Users build this too, so only the checks of the flake run the tests.
  inherit doCheck;

  # The tests listen on localhost.
  __darwinAllowLocalNetworking = true;

  # `tj` doesn't find binaries of Cargo when `build.target` is configured, as it is here.
  checkFlags = [ "--skip=verify::cargo_binaries" ];

  postInstall = ''
    wrapProgram $out/bin/tj \
      --suffix PATH : ${lib.makeBinPath [ git ]}
  '';

  meta = {
    inherit (cargoToml.package) description;
    license = lib.licenses.cc0;
    mainProgram = "tj";
  };
}

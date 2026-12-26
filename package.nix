{
  lib,
  rustPlatform,
  makeWrapper,
  pkg-config,
  aws-lc,
  git,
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
      ./src
      ./tests
    ];
  };

  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [
    makeWrapper
    pkg-config
  ];

  buildInputs = [ aws-lc ];

  # The tests listen on localhost.
  __darwinAllowLocalNetworking = true;

  postInstall = ''
    wrapProgram $out/bin/toy-verify \
      --suffix PATH : ${lib.makeBinPath [ git ]}
  '';

  meta = {
    inherit (cargoToml.package) description;
    license = lib.licenses.cc0;
    mainProgram = "toy-verify";
  };
}

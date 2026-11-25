{
  description = "Myr terminal UI framework and configuration language tooling";
  inputs = {
    crane.url = "github:ipetkov/crane";
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = { url = "github:oxalica/rust-overlay"; inputs.nixpkgs.follows = "nixpkgs"; };
  };
  outputs = { self, nixpkgs, rust-overlay, crane }:
    let
      systems = [ "aarch64-darwin" "x86_64-darwin" "aarch64-linux" "x86_64-linux" ];
      eachSystem = nixpkgs.lib.genAttrs systems;
      settings = system:
        let
          pkgs = import nixpkgs { inherit system; overlays = [ rust-overlay.overlays.default ]; };
          toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          craneLib = (crane.mkLib pkgs).overrideToolchain toolchain;
          src = pkgs.lib.fileset.toSource { root = ./.; fileset = pkgs.lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./.cargo/config.toml ./crates ./test_support ./syntax ./ftdetect ./lua ]; };
          args = { inherit src; pname = "myr"; version = "0.1.0"; cargoExtraArgs = "--workspace --all-features --locked --offline"; strictDeps = true; };
          package = craneLib.buildPackage (args // { cargoArtifacts = craneLib.buildDepsOnly args; });
        in { inherit pkgs toolchain package; };
    in {
      packages = eachSystem (system: { default = (settings system).package; });
      apps = eachSystem (system: { default = { type = "app"; program = "${(settings system).package}/bin/myr-lsp"; }; });
      devShells = eachSystem (system: let s = settings system; in {
        default = s.pkgs.mkShell {
          packages = [ s.toolchain s.pkgs.just s.pkgs.neovim (s.pkgs.python3.withPackages (p: [ p.pyte p.pillow ])) ];
          shellHook = ''
            export CARGO_HOME="$PWD/.cargo-home"
            export CARGO_TARGET_DIR="$PWD/target"
          '';
        };
      });
      checks = eachSystem (system: { tests = (settings system).package; });
    };
}

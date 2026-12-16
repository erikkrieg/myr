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
          src = pkgs.lib.fileset.toSource {
            root = ./.;
            fileset = pkgs.lib.fileset.unions [
              ./Cargo.toml ./Cargo.lock ./.cargo/config.toml ./crates ./test_support ./editors
              ./LICENSE-MIT ./LICENSE-APACHE ./THIRD_PARTY.md
            ];
          };
          license = with pkgs.lib.licenses; [ mit asl20 ];
          buildPackage = options: craneLib.buildPackage (options // {
            meta = { inherit license; };
            MYR_BUILD_REVISION = self.rev or self.dirtyRev or "development";
            postInstall = ''
              dest="$out/share/licenses/${options.pname}"
              install -Dm644 -t "$dest" LICENSE-MIT LICENSE-APACHE THIRD_PARTY.md
              install -Dm644 -t "$dest/crates/myr-layout/licenses" crates/myr-layout/licenses/{Catppuccin,Dracula}.txt
            '';
          });
          args = {
            inherit src;
            pname = "myr";
            version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
            cargoExtraArgs = "--workspace --all-features --locked --offline";
            strictDeps = true;
          };
          workspace = buildPackage (args // {
            cargoArtifacts = craneLib.buildDepsOnly args;
            nativeCheckInputs = [ pkgs.python3 pkgs.bash pkgs.coreutils ];
            MYR_TEST_PYTHON = "${pkgs.python3}/bin/python3";
          });
          serverArgs = args // { pname = "myr-lsp"; cargoExtraArgs = "-p myr-lsp --locked --offline"; };
          server = buildPackage (serverArgs // { cargoArtifacts = craneLib.buildDepsOnly serverArgs; });
          configArgs = args // { pname = "myr-config"; cargoExtraArgs = "-p myr-language --bin myr-config --locked --offline"; };
          config = buildPackage (configArgs // { cargoArtifacts = craneLib.buildDepsOnly configArgs; });
          demoArgs = args // {
            pname = "myr-demos";
            cargoExtraArgs = "-p myr --all-features --locked --offline --example showcase --example playground --example layout --example background --example shared-data";
            doCheck = false;
          };
          demos = buildPackage (demoArgs // {
            cargoArtifacts = craneLib.buildDepsOnly (demoArgs // {
              buildPhaseCargoCommand = "cargo build --release ${demoArgs.cargoExtraArgs}";
            });
            installPhaseCommand = ''
              mkdir -p "$out/bin"
              for name in showcase playground layout background shared-data; do
                cp "target/release/examples/$name" "$out/bin/myr-$name"
              done
            '';
          });
          plugin = pkgs.vimUtils.buildVimPlugin {
            pname = "myr.nvim";
            version = args.version;
            meta = { inherit license; };
            src = pkgs.lib.fileset.toSource {
              root = ./editors/neovim;
              fileset = pkgs.lib.fileset.unions [
                ./editors/neovim/README.md ./editors/neovim/ftdetect
                ./editors/neovim/syntax ./editors/neovim/lua ./editors/neovim/lsp
                ./editors/neovim/doc ./editors/neovim/ftplugin
              ];
            };
            postInstall = ''
              install -m644 ${./LICENSE-MIT} "$out/LICENSE-MIT"
              install -m644 ${./LICENSE-APACHE} "$out/LICENSE-APACHE"
            '';
          };
          packageContents = pkgs.runCommand "myr-package-contents" {} ''
            test -x ${server}/bin/myr-lsp
            test -x ${config}/bin/myr-config
            for name in showcase playground layout background shared-data; do
              test -x "${demos}/bin/myr-$name"
            done
            for dest in ${server}/share/licenses/myr-lsp ${config}/share/licenses/myr-config ${demos}/share/licenses/myr-demos; do
              for file in LICENSE-MIT LICENSE-APACHE THIRD_PARTY.md crates/myr-layout/licenses/{Catppuccin,Dracula}.txt; do
                cmp "${src}/$file" "$dest/$file"
              done
            done
            for file in LICENSE-MIT LICENSE-APACHE; do
              cmp "${src}/$file" "${plugin}/$file"
            done
            for file in README.md ftdetect/myr.vim syntax/myr.vim lua/myr/{init,health}.lua lsp/myr.lua doc/myr.txt ftplugin/myr.lua; do
              cmp "${src}/editors/neovim/$file" "${plugin}/$file"
            done
            for path in Cargo.toml session.lua src tests crates; do
              test ! -e "${plugin}/$path"
            done
            touch "$out"
          '';
        in { inherit pkgs toolchain workspace server config plugin demos packageContents; };
    in {
      packages = eachSystem (system: let s = settings system; in {
        default = s.server;
        myr-lsp = s.server;
        myr-config = s.config;
        myr-neovim = s.plugin;
        myr-demos = s.demos;
      });
      apps = eachSystem (system: let
        s = settings system;
        serverApp = { type = "app"; program = "${s.server}/bin/myr-lsp"; };
        demo = name: { type = "app"; program = "${s.demos}/bin/myr-${name}"; };
      in {
        default = serverApp;
        myr-lsp = serverApp;
        myr-config = { type = "app"; program = "${s.config}/bin/myr-config"; };
        demo-showcase = demo "showcase";
        demo-playground = demo "playground";
        demo-layout = demo "layout";
        demo-background = demo "background";
        demo-shared-data = demo "shared-data";
      });
      devShells = eachSystem (system: let s = settings system; in {
        app = s.pkgs.mkShell {
          packages = [ s.toolchain s.pkgs.git ];
          CARGO_NET_GIT_FETCH_WITH_CLI = "true";
        };
        default = s.pkgs.mkShell {
          packages = [ s.toolchain s.pkgs.just s.pkgs.neovim s.pkgs.cargo-deny (s.pkgs.python3.withPackages (p: [ p.pyte p.pillow ])) ];
          shellHook = ''
            export CARGO_HOME="$PWD/.cargo-home"
            export CARGO_TARGET_DIR="$PWD/target"
          '';
        };
      });
      checks = eachSystem (system: let s = settings system; in {
        tests = s.workspace;
        inherit (s) packageContents;
      });
    };
}

{
  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    flake-parts.url = "github:hercules-ci/flake-parts";
    fenix = {
      url = "github:nix-community/fenix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Verusのreleaseのzip。バージョンを上げるときは、2つのinputのURL、`nix/verus.nix`の`version`、`rust-toolchain.toml`の`channel`と
    # 下の`stable`の`sha256`、`eml_heap`と`eml_steps`のvstdのバージョンを揃えて変え、`cargo verus verify --check-toolchain`で確かめる
    # (docs/implementation/testing.mdの「Verus」)
    verus-aarch64-darwin = {
      url = "https://github.com/verus-lang/verus/releases/download/release%2F0.2026.12.06.d8ac11a/verus-0.2026.12.06.d8ac11a-arm64-macos.zip";
      flake = false;
    };
    verus-x86_64-linux = {
      url = "https://github.com/verus-lang/verus/releases/download/release%2F0.2026.12.06.d8ac11a/verus-0.2026.12.06.d8ac11a-x86-linux.zip";
      flake = false;
    };
    # verusfmtのreleaseのtar.xz。rustfmtは`verus!`の中を整えないので、`eml_heap`と`eml_steps`のコードはこれで整える。
    # バージョンを上げるときは、2つのinputのURLと`nix/verusfmt.nix`の`version`を揃えて変える (docs/implementation/testing.mdの「Verus」)
    verusfmt-aarch64-darwin = {
      url = "https://github.com/verus-lang/verusfmt/releases/download/v0.7.5/verusfmt-aarch64-apple-darwin.tar.xz";
      flake = false;
    };
    verusfmt-x86_64-linux = {
      url = "https://github.com/verus-lang/verusfmt/releases/download/v0.7.5/verusfmt-x86_64-unknown-linux-gnu.tar.xz";
      flake = false;
    };
  };
  outputs =
    inputs@{ flake-parts, ... }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [
        "x86_64-linux"
        "aarch64-darwin"
        "aarch64-linux"
      ];

      perSystem =
        { pkgs, system, ... }:
        let
          fenix = inputs.fenix.packages.${system};
          hasVerus = inputs ? "verus-${system}";
          # Rust の部品は stable も nightly も fenix から取る。stable はバージョンを `rust-toolchain.toml` から取り、
          # devShell、`nix build`、Verus と、nix の外の rustup が同じバージョンを使う (docs/implementation/testing.md の「Verus」)
          pin = {
            channel = (pkgs.lib.importTOML ./rust-toolchain.toml).toolchain.channel;
            sha256 = "sha256-W3A3rtdDaQW5yOvFr5JVTfngRUCKKUqPCPIW/3aH0nM=";
          };
          stable = fenix.toolchainOf pin;
          devToolchain = stable.withComponents [
            "cargo"
            "rustc"
            "rust-src"
            "clippy"
            "rustfmt"
            "rust-analyzer"
          ];
          # CI の Windows と Linux の target の clippy を、link せずに開発機で流すための toolchain
          # (docs/implementation/testing.md の「OS ごとのテスト」)
          crossToolchain = fenix.combine (
            [
              stable.cargo
              stable.rustc
              stable.clippy
            ]
            ++ map (target: (fenix.targets.${target}.toolchainOf pin).rust-std) [
              "x86_64-pc-windows-msvc"
              "x86_64-unknown-linux-gnu"
              "aarch64-unknown-linux-gnu"
              "aarch64-apple-darwin"
            ]
          );
          rustPlatform = pkgs.makeRustPlatform {
            cargo = stable.cargo;
            rustc = stable.rustc;
          };
          # Miri だけが nightly を要る (docs/implementation/testing.md の「Miri」)
          nightly = fenix.complete.withComponents [
            "cargo"
            "rustc"
            "miri"
            "rust-src"
          ];
          verus = pkgs.callPackage ./nix/verus.nix {
            toolchain = stable.rustc;
            src = inputs."verus-${system}";
          };
          verusfmt = pkgs.callPackage ./nix/verusfmt.nix {
            src = inputs."verusfmt-${system}";
          };
          # rustcはx86_64のLinuxで既定に自分のLLDでリンクし、nixのldのラッパーを通らない。するとQtとlibstdc++への
          # RUNPATHが付かず、テストのバイナリも`nix build`の`eml`も共有ライブラリを見つけられないので、ラッパーの
          # ldに戻す (docs/implementation/testing.mdの「CI」)
          systemLinker = pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
            CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-Clinker-features=-lld";
          };
          basePackages = [
            devToolchain
            pkgs.cargo-about
            pkgs.cargo-insta
            pkgs.cargo-nextest
          ]
          # LinuxではnativeのGUIのbackendがQt 6の開発用のファイルを要る (docs/implementation/testing.mdの「CI」)
          ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
            pkgs.qt6.qtbase
            pkgs.pkg-config
            # bench/のスクリプトは命令の数をvalgrindで、常駐メモリをGNUのtimeで測る。valgrindはaarch64-darwinで組めないので、Linuxにだけ入れる
            # (docs/implementation/benchmarks.mdの「命令の数の測り方」)
            pkgs.valgrind
            pkgs.time
          ];
          # cargo は外部サブコマンドを PATH より先に $CARGO_HOME/bin から探す。rustup が入っていると
          # ~/.cargo/bin の cargo-clippy や cargo-miri (rustup のプロキシ) が fenix のものより先に当たるので、
          # どの devShell も rustup のない CARGO_HOME を使う
          shellHook = ''
            export CARGO_HOME="''${XDG_CACHE_HOME:-$HOME/.cache}/eml-cargo-home"
          '';
        in
        {
          packages = rec {
            eml = rustPlatform.buildRustPackage {
              pname = "eml";
              version = "0.0.0";
              src = ./.;
              cargoLock = {
                lockFile = ./Cargo.lock;
              };
              cargoBuildFlags = [
                "-p"
                "eml_cli"
              ];
              buildFeatures = [ "gui-native" ];
              # Qt 6はシステムのライブラリとして動的にリンクする (docs/implementation/distribution.md)
              nativeBuildInputs = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
                pkgs.pkg-config
                pkgs.qt6.qtbase
                pkgs.qt6.wrapQtAppsHook
              ];
              buildInputs = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.qt6.qtbase ];
              # nix の build の sandbox には /usr/bin/env が無く、shebang の行を解決できない
              # (docs/implementation/testing.md の「nix build の中で流さないテスト」)
              checkFlags = [
                "--skip"
                "cli::a_script_with_a_shebang_runs_directly"
              ];
              # 他者のcrateのライセンスの全文と、Qtが求めるGNU GPLとLGPLの全文をバイナリと一緒に配る
              # (docs/implementation/architecture.mdの「外部 crate」)
              postInstall = ''
                install -Dm644 -t $out/share/doc/eml LICENSE.txt THIRD-PARTY-LICENSES.md licenses/GPL-3.0.txt licenses/LGPL-3.0.txt
              '';
              # nixpkgsのcargoのhookは、既定でaws-lc-sysなどにシステムのライブラリを求めさせる。devShellの`cargo build`と
              # 同じく、rustlsの暗号の実装はcrateが組むAWS-LCを使い、バイナリに入れる
              dontCargoUseSystemLibs = true;
              env = systemLinker;
              meta.license = pkgs.lib.licenses.mit;
            };
            # プロファイル用のビルドの`eml`。設定ファイルが`cfg(eml_prof)`とフレームポインタの保持を組にして立てる
            # (docs/implementation/architecture.mdの「リポジトリ」)。そのテストはCIの`prof`のジョブが流すので、ここでは流さない。
            # 設定ファイルはstoreの絶対パスで渡す。cargo-auditableがcrateのディレクトリから`cargo metadata`を呼ぶので、
            # 相対パスでは見つからず、`KEY=VALUE`の形の指定として読まれて落ちる
            eml-prof = eml.overrideAttrs (old: {
              pname = "eml-prof";
              cargoBuildFlags = old.cargoBuildFlags ++ [
                "--config"
                "${./.cargo/prof.toml}"
              ];
              doCheck = false;
              # 入れたバイナリで1回記録し、記録できるビルドであることを確かめる。既定のビルドの`--prof`は使い方の誤りで、
              # 2で終わる (docs/spec/profile.mdの「コマンド」)
              doInstallCheck = true;
              installCheckPhase = ''
                runHook preInstallCheck
                $out/bin/eml run --gui stub --load-only --prof "$TMPDIR/p.prof" bench/fib.em
                test -s "$TMPDIR/p.prof"
                runHook postInstallCheck
              '';
              meta = old.meta // {
                mainProgram = "eml";
              };
            });
            default = eml;
          }
          // pkgs.lib.optionalAttrs hasVerus { inherit verus verusfmt; };

          devShells = {
            default = pkgs.mkShell {
              packages =
                basePackages
                ++ pkgs.lib.optionals hasVerus [
                  verus
                  verusfmt
                ];
              env = systemLinker;
              inherit shellHook;
            };
            # VerusとverusfmtのないdevShell。Verusのreleaseのzip (約490 MB) はflakeのinputで、それを使うshellに入るときだけ取るので、
            # Verusを使わないCIのジョブはこのshellを通す (docs/implementation/testing.mdの「CI」)
            base = pkgs.mkShell {
              packages = basePackages;
              env = systemLinker;
              inherit shellHook;
            };
            miri = pkgs.mkShell {
              packages = [ nightly ];
              inherit shellHook;
            };
            # toolchain の sysroot が違うので、ふだんの target/ の build を捨てないように置き場所を分ける
            cross = pkgs.mkShell {
              packages = [ crossToolchain ];
              shellHook = shellHook + ''
                export CARGO_TARGET_DIR="$PWD/target/cross"
              '';
            };
          };
        };
    };
}

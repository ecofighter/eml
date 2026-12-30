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
          # パッケージの`eml`のfeature。`nix/dist.sh`が組む`eml`と、nixpkgsのcargoのhookがテストする`eml`は、
          # このfeatureで揃える
          features = "gui-native";
          # パッケージのソース。`target/`と`result*`を除くので、`path:`のflakeで組んでも、sandboxは古い成果物を
          # 持たない新しいtargetのディレクトリで組む (docs/spec/native.mdの「ABIの識別子」)
          src = pkgs.lib.cleanSourceWith {
            src = ./.;
            filter =
              path: _type:
              let
                rel = pkgs.lib.removePrefix (toString ./. + "/") (toString path);
              in
              rel != "target" && builtins.match "result.*" rel == null;
          };
          # パッケージの組み立ては`nix/dist.sh`を1回呼ぶだけである。続けて、置いた実行系のライブラリのハッシュを
          # 控え、入れた後の検査が、fixupPhaseを経てもバイトが`nix/runtime.sh`の書いたままであることを確かめる
          dist = flags: ''
            runHook preBuild
            bash nix/dist.sh ${flags} "$out"
            (cd "$out" && find lib/eml/runtime -type f | LC_ALL=C sort | xargs sha256sum) >"$NIX_BUILD_TOP/runtime.sha256"
            runHook postBuild
          '';
          keepsRuntime = ''
            (cd "$out" && sha256sum --check --quiet "$NIX_BUILD_TOP/runtime.sha256")
          '';
          # 入れた`eml`でhello worldを組んで動かす。ラッパーを通す呼び出しと、`$TMPDIR`に置いたシンボリックリンクを
          # 通す呼び出しの両方で、`eml`が`bin/`の隣の`lib/eml/runtime`を見つけることを確かめる
          # (docs/spec/build.mdの「実行系のディレクトリ」)。Linuxではリンクの先がラッパーで、ラッパーは`.eml-wrapped`を
          # 絶対のパスで動かすので、2つ目は`nix profile`のシンボリックリンクを写したものである
          buildsHello = ''
            printf 'main : Unit -> <IO> Unit\nmain () = println "hello"\n' >"$TMPDIR/hello.em"
            $out/bin/eml build -o "$TMPDIR/hello" "$TMPDIR/hello.em"
            test "$("$TMPDIR/hello")" = hello
            mkdir "$TMPDIR/link"
            ln -s $out/bin/eml "$TMPDIR/link/eml"
            "$TMPDIR/link/eml" build -o "$TMPDIR/hello2" "$TMPDIR/hello.em"
            test "$("$TMPDIR/hello2")" = hello
          '';
        in
        {
          packages = rec {
            eml = rustPlatform.buildRustPackage {
              pname = "eml";
              version = (pkgs.lib.importTOML ./Cargo.toml).workspace.package.version;
              inherit src;
              cargoLock = {
                lockFile = ./Cargo.lock;
              };
              # 配布物は`nix/dist.sh`だけが組み立てる。`eml`と実行系のライブラリを組み、`$out`に置く
              # (docs/implementation/distribution.mdの「配布物の配置」)。sandboxは新しいtargetのディレクトリで組むので、
              # ABIの識別子は組んだコードのソースを表す (docs/spec/native.mdの「ABIの識別子」)。
              # テストはnixpkgsのcargoのhookがreleaseで流す
              buildPhase = dist "--features ${features}";
              installPhase = ''
                runHook preInstall
                runHook postInstall
              '';
              buildFeatures = [ features ];
              # fixupPhaseのstripは`bin`だけにかける。`lib/eml/runtime`のアーカイブは`nix/runtime.sh`が書いたバイトのまま
              # 置く (docs/implementation/distribution.mdの「配布物の配置」)
              stripDebugList = [ "bin" ];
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
              # テストのバイナリをどれもthin LTOでリンクすると、組むだけで流す時間の何倍もかかるので、テストのビルドだけLTOを切る。
              # 入れる`eml`は`nix/dist.sh`がthin LTOで組み終えていて、変わらない (docs/implementation/testing.mdの「CI」)
              preCheck = ''
                export CARGO_PROFILE_RELEASE_LTO=off
              '';
              doInstallCheck = true;
              installCheckPhase = ''
                runHook preInstallCheck
                ${keepsRuntime}
                ${buildsHello}
                runHook postInstallCheck
              '';
              # nixpkgsのcargoのhookは、既定でaws-lc-sysなどにシステムのライブラリを求めさせる。devShellの`cargo build`と
              # 同じく、rustlsの暗号の実装はcrateが組むAWS-LCを使い、バイナリに入れる
              dontCargoUseSystemLibs = true;
              env = systemLinker // {
                CARGO_NET_OFFLINE = "true";
              };
              meta.license = pkgs.lib.licenses.mit;
            };
            # プロファイル用のビルドの`eml`。設定ファイルが`cfg(eml_prof)`とフレームポインタの保持を組にして立てる
            # (docs/implementation/architecture.mdの「リポジトリ」)。そのテストはCIの`prof`のジョブが流すので、ここでは流さない。
            # 実行系のライブラリは既定のものを置くので、この`eml build`が組むアプリは記録しない
            eml-prof = eml.overrideAttrs (old: {
              pname = "eml-prof";
              buildPhase = dist "--prof --features ${features}";
              doCheck = false;
              # 入れたバイナリで1回記録し、記録できるビルドであることを確かめる。既定のビルドの`--prof`は使い方の誤りで、
              # 2で終わる (docs/spec/profile.mdの「コマンド」)
              doInstallCheck = true;
              installCheckPhase = ''
                runHook preInstallCheck
                ${keepsRuntime}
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

{
  description = "cake — Hyprland desktop bar (Material 3)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
  };

  outputs =
    {
      self,
      nixpkgs,
    }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      gtk4-layer-shell = pkgs.gtk4-layer-shell.overrideAttrs (old: {
        patches = (old.patches or [ ]) ++ [ ./nix/gtk4-layer-shell-monitors.patch ];
      });
      runtimeDeps = with pkgs; [
        pipewire
        wireplumber
        systemd
        util-linux
        uwsm
      ];
    in
    {
      packages.${system}.default = pkgs.rustPlatform.buildRustPackage {
        pname = "cake";
        version = "0.1.0";
        src = self;

        cargoLock.lockFile = ./Cargo.lock;

        nativeBuildInputs = with pkgs; [
          pkg-config
          wrapGAppsHook4
        ];

        buildInputs = [
          gtk4-layer-shell
        ] ++ (with pkgs; [
          gtk4
        ]);

        preFixup = ''
          gappsWrapperArgs+=(--prefix PATH : ${pkgs.lib.makeBinPath runtimeDeps})
        '';

        meta = {
          description = "Hyprland desktop bar built with Relm4 and GTK 4 layer-shell";
          mainProgram = "cake";
          license = pkgs.lib.licenses.gpl3Plus;
          platforms = pkgs.lib.platforms.linux;
        };
      };

      devShells.${system}.default = pkgs.mkShell {
        nativeBuildInputs = with pkgs; [
          rustc
          cargo
          clippy
          rustfmt
          pkg-config
          zbus-xmlgen
        ];
        buildInputs = [
          gtk4-layer-shell
        ] ++ (with pkgs; [
          dbus
          gtk4
        ]);
      };
    };
}
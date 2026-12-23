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
    in
    {
      devShells.${system}.default = pkgs.mkShell {
        nativeBuildInputs = with pkgs; [
          rustc
          cargo
          clippy
          rustfmt
          pkg-config
          zbus-xmlgen
        ];
        buildInputs = with pkgs; [
          dbus
          gtk4
          gtk4-layer-shell
          libpulseaudio
        ];
      };
    };
}
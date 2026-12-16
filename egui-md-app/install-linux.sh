#!/usr/bin/env bash
# Installe egui-md-app pour l'utilisateur sous Linux (freedesktop : KDE, GNOME…) : l'application apparaît dans le
# menu, ouvre les .md (« Ouvrir avec ») et sa fenêtre peut être épinglée à la barre des tâches.
#
#   egui-md-app/install-linux.sh               compile en release puis installe dans ~/.local
#   egui-md-app/install-linux.sh --uninstall   retire ce qui a été installé
#   PREFIX=/autre/dossier egui-md-app/install-linux.sh
#
# Copiés : bin/egui-md-app (une copie : une compilation ultérieure ne change rien avant de relancer le script),
# l'icône (share/icons/hicolor/{scalable,256x256}/apps/egui-md.*) et share/applications/egui-md-app.desktop.
# StartupWMClass=egui-md-app est l'app_id que src/main.rs donne à la fenêtre : la barre des tâches retrouve le lanceur
# d'une fenêtre par lui.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(dirname "$here")"
prefix="${PREFIX:-$HOME/.local}"
bin="$prefix/bin"
share="$prefix/share"
icons="$share/icons/hicolor"
desktop="$share/applications/egui-md-app.desktop"

refresh() {
    command -v update-desktop-database >/dev/null && update-desktop-database "$share/applications" 2>/dev/null || true
    command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -f -t "$icons" 2>/dev/null || true
    # KDE : le menu et la barre des tâches lisent la base sycoca
    for k in kbuildsycoca6 kbuildsycoca5; do command -v "$k" >/dev/null && "$k" >/dev/null 2>&1 || true; done
}

if [[ "${1:-}" == "--uninstall" ]]; then
    rm -fv "$bin/egui-md-app" "$icons/scalable/apps/egui-md.svg" "$icons/256x256/apps/egui-md.png" "$desktop"
    refresh
    exit 0
fi

(cd "$repo" && cargo build --release -p egui-md-app)

mkdir -p "$bin" "$icons/scalable/apps" "$icons/256x256/apps" "$share/applications"
# retiré d'abord : copier sur un exécutable en cours d'exécution échoue (« Text file busy »)
rm -f "$bin/egui-md-app"
install -m755 "$repo/target/release/egui-md-app" "$bin/egui-md-app"
install -m644 "$here/assets/app_icon/egui-md-app.svg" "$icons/scalable/apps/egui-md.svg"
install -m644 "$here/assets/app_icon/egui-md-app_256.png" "$icons/256x256/apps/egui-md.png"
cat > "$desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Markdown (egui-md)
GenericName=Éditeur Markdown
Comment=Éditeur Markdown WYSIWYG
Exec=$bin/egui-md-app %f
Icon=egui-md
Terminal=false
Categories=Utility;TextEditor;
MimeType=text/markdown;text/x-markdown;
StartupWMClass=egui-md-app
DESKTOP
refresh
echo "Installé dans $prefix : lancez « Markdown (egui-md) » depuis le menu, puis épinglez-le depuis son icône."

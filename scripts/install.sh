#!/bin/sh
# Installs the latest sharp-search release for Linux or macOS.
#   curl -LsSf https://raw.githubusercontent.com/akshatchoksi8/sharp-search-rs/main/scripts/install.sh | sh
set -eu
REPO="${SHARP_SEARCH_REPO:-akshatchoksi8/sharp-search-rs}"
VERSION="${1:-latest}"
OS="$(uname -s)"
ARCH="$(uname -m)"
case "$OS" in
  Linux)
    case "$ARCH" in
      x86_64|amd64) TARGET="x86_64-unknown-linux-gnu" ;;
      aarch64|arm64) TARGET="aarch64-unknown-linux-gnu" ;;
      *) echo "unsupported Linux architecture: $ARCH" >&2; exit 1 ;;
    esac ;;
  Darwin)
    case "$ARCH" in
      x86_64) TARGET="x86_64-apple-darwin" ;;
      arm64) TARGET="aarch64-apple-darwin" ;;
      *) echo "unsupported macOS architecture: $ARCH" >&2; exit 1 ;;
    esac ;;
  *) echo "unsupported OS: $OS (on Windows use scripts/install.ps1)" >&2; exit 1 ;;
esac
ASSET="sharp-search-$TARGET"
if [ "$VERSION" = "latest" ]; then
  URL="https://github.com/$REPO/releases/latest/download/$ASSET"
else
  VERSION="${VERSION#v}"
  URL="https://github.com/$REPO/releases/download/v$VERSION/$ASSET"
fi
DIR="${SHARP_SEARCH_INSTALL_DIR:-$HOME/.local/bin}"
mkdir -p "$DIR"
echo "Downloading $URL"
if command -v curl >/dev/null 2>&1; then
  curl -fsSL "$URL" -o "$DIR/sharp-search"
else
  wget -qO "$DIR/sharp-search" "$URL"
fi
chmod +x "$DIR/sharp-search"
echo "Installed $DIR/sharp-search"
"$DIR/sharp-search" --version
case ":$PATH:" in
  *":$DIR:"*) ;;
  *) echo "Add $DIR to your PATH to run 'sharp-search' from any shell." ;;
esac

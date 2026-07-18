#!/bin/sh
# astrophile installer: grabs the latest release binary, falls back to cargo.
set -eu

REPO="hongnoul/astrophile"
BIN_DIR="${BIN_DIR:-$HOME/.local/bin}"

main() {
    os=$(uname -s); arch=$(uname -m)
    if [ "$os" = "Linux" ] && [ "$arch" = "x86_64" ]; then
        tag=$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" \
            | grep -o '"tag_name": *"[^"]*"' | head -1 | cut -d'"' -f4) || tag=""
        if [ -n "$tag" ]; then
            url="https://github.com/$REPO/releases/download/$tag/astrophile-$tag-x86_64-linux.tar.gz"
            tmp=$(mktemp -d)
            trap 'rm -rf "$tmp"' EXIT
            echo "Downloading astrophile $tag..."
            curl -fsSL "$url" | tar -xz -C "$tmp"
            mkdir -p "$BIN_DIR"
            install -m755 "$tmp/astrophile" "$BIN_DIR/astrophile"
            echo "Installed to $BIN_DIR/astrophile"
            case ":$PATH:" in
                *":$BIN_DIR:"*) ;;
                *) echo "NOTE: add $BIN_DIR to your PATH" ;;
            esac
            exit 0
        fi
        echo "No release found, building from source..."
    else
        echo "No prebuilt binary for $os/$arch, building from source..."
    fi
    command -v cargo >/dev/null 2>&1 || {
        echo "error: need cargo (https://rustup.rs) to build from source" >&2
        exit 1
    }
    cargo install --git "https://github.com/$REPO" --locked
}

main "$@"

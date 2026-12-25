#!/usr/bin/env bash
# Builds the release and packs it with its licences into dist/.
# On macOS, SIGN_IDENTITY holds the name of a "Developer ID Application" certificate. Without it
# the programs get an ad-hoc signature, and macOS warns when somebody opens a downloaded copy.
set -euo pipefail
cd "$(dirname "$0")/.."

name=$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -1)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
target=$(rustc -vV | sed -n 's/^host: //p')
folder="$name-$version-$target"
info_plist=packaging/macos/Info.plist
features=()
if [ -f "$info_plist" ]; then
    features=(--features gui)
fi

sign() {
    if [ -n "${SIGN_IDENTITY:-}" ]; then
        codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$1"
    else
        codesign --force --sign - "$1"
    fi
    codesign --verify --strict --verbose=2 "$1"
}

# The menu entry and the icon, to be copied to ~/.local/share.
add_desktop_entry() {
    local share="dist/$folder/share"
    mkdir -p "$share/applications" "$share/icons/hicolor/scalable/apps"
    cp "packaging/linux/$name.desktop" "$share/applications/"
    cp assets/logo/logo.svg "$share/icons/hicolor/scalable/apps/$name.svg"
}

make_app() {
    local contents="dist/$folder/$name.app/Contents"
    mkdir -p "$contents/MacOS" "$contents/Resources"
    sed "s/@VERSION@/$version/g" "$info_plist" > "$contents/Info.plist"
    cp packaging/macos/icon.icns "$contents/Resources/icon.icns"
    cp THIRD_PARTY_LICENSES.txt LICENSE "$contents/Resources/"
    cp "$binary" "$contents/MacOS/$name"
}

# Without this the program would hold the paths of the computer that built it.
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$cargo_home=/cargo"
cargo build --release --locked ${features[@]+"${features[@]}"}
binary="${CARGO_TARGET_DIR:-target}/release/$name"
# A fixed name of the accessibility bus, which looks like a path in the home directory of root.
bus_name=/org/a11y/atspi/accessible/root/
for private_path in "$cargo_home/" "$PWD/" "$HOME/"; do
    # No `grep -q`, which would end early and fail the pipe.
    if LC_ALL=C sed "s#$bus_name##g" "$binary" | grep -aF "$private_path" > /dev/null; then
        echo "the program holds the path $private_path" >&2
        exit 1
    fi
done

rm -rf "dist/$folder"
mkdir -p "dist/$folder/docs" "dist/$folder/assets/logo"
cp "$binary" LICENSE THIRD_PARTY_LICENSES.txt README.md README.en.md CHANGELOG.md SECURITY.md "dist/$folder/"
# The pictures of the README.
cp docs/*.png "dist/$folder/docs/"
cp assets/logo/logo.svg "dist/$folder/assets/logo/"

if [ "$(uname)" = Darwin ]; then
    sign "dist/$folder/$name"
    if [ -f "$info_plist" ]; then
        make_app
        plutil -lint "dist/$folder/$name.app/Contents/Info.plist"
        sign "dist/$folder/$name.app"
    fi
    archive="$folder.zip"
    rm -f "dist/$archive"
    ditto -c -k --keepParent "dist/$folder" "dist/$archive"
else
    add_desktop_entry
    archive="$folder.tar.gz"
    # Without the name of the user who builds it.
    tar --owner=0 --group=0 --numeric-owner -C dist -czf "dist/$archive" "$folder"
fi
"dist/$folder/$name" --version
echo "dist/$archive"

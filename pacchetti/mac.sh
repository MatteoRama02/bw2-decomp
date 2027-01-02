#!/bin/bash
# Crea il .dmg e lo .zip per i launcher.
# Uso: pacchetti/mac.sh VERSIONE ESEGUIBILE USCITA.dmg USCITA.zip
set -euo pipefail
version=$1 binary=$2 output=$3 archive=$4
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
app="$work/dmg/bw2-decomp.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
cp "$binary" "$app/MacOS/bw2-decomp"
chmod 755 "$app/MacOS/bw2-decomp"
cp "$here/icona.icns" "$here/../LICENSE" "$app/Resources/"
cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>bw2-decomp</string>
<key>CFBundleIdentifier</key><string>io.github.matteorama02.bw2-decomp</string>
<key>CFBundleExecutable</key><string>bw2-decomp</string>
<key>CFBundleIconFile</key><string>icona</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>${version%%-*}</string>
<key>CFBundleVersion</key><string>${version%%-*}</string>
<key>CFBundleDevelopmentRegion</key><string>it</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Info.plist"
codesign --force --sign - "$work/dmg/bw2-decomp.app"
codesign --verify --strict "$work/dmg/bw2-decomp.app"
cp "$here/LEGGIMI.txt" "$here/../LICENSE" "$work/dmg/"
if [ -f "$here/../LICENZE-LIBRERIE.txt" ]; then cp "$here/../LICENZE-LIBRERIE.txt" "$work/dmg/"; fi
# RecompLauncher legge recomplauncher.json accanto all'app, in cima allo .zip.
mkdir "$work/zip"
cp -R "$work/dmg/." "$work/zip/"
cp "$here/../recomplauncher.json" "$work/zip/"
ditto -c -k --norsrc --noextattr "$work/zip" "$archive"
ln -s /Applications "$work/dmg/Applications"
hdiutil create -quiet -fs HFS+ -format UDZO -volname "bw2-decomp $version" -srcfolder "$work/dmg" -ov "$output"
rm -rf "$work"

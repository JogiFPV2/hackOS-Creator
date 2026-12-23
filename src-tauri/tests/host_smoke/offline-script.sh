#!/bin/bash
# Runs install_offline.sh on macOS with a small stand-in for InstallAssistant.pkg:
# an ExFAT volume that is mounted by hand (as in Recovery) and an APFS target.
set -euo pipefail
script="$(cd "$(dirname "$0")/../../src/safety" && pwd)/install_offline.sh"
work="$(mktemp -d)"
devices=()
cleanup() { for d in "${devices[@]}"; do hdiutil detach -force "$d" >/dev/null 2>&1 || true; done; rm -rf "$work"; }
trap cleanup EXIT
attach() { hdiutil attach "$@" | awk 'NR == 1 { print $1 }'; }

app="$work/root/Applications/Install macOS Test.app/Contents/MacOS"
mkdir -p "$app"
cat >"$app/InstallAssistant" <<'APP'
#!/bin/bash
printf '%s\n' "$0" >"$HACKOS_TEST_RESULT"
APP
chmod +x "$app/InstallAssistant"
pkgbuild --quiet --root "$work/root" --identifier test.installassistant --version 1 --install-location / "$work/InstallAssistant.pkg"

mkdir "$work/stick"
cp "$work/InstallAssistant.pkg" "$work/stick/"
cp "$script" "$work/stick/install.sh"
hdiutil create -quiet -layout GPTSPUD -fs ExFAT -volname HACKOS -size 64m -srcfolder "$work/stick" -format UDRW "$work/stick.dmg"
hdiutil create -quiet -layout GPTSPUD -fs APFS -volname "hackOS Target" -size 200m "$work/target.dmg"
stick="$(attach -nomount "$work/stick.dmg")"
devices+=("$stick")
devices+=("$(attach "$work/target.dmg")")

# The commands from the installation guide, limited to the test image.
sudo mkdir /Volumes/HACKOS
for d in "$stick"s[123]; do sudo mount_exfat "$d" /Volumes/HACKOS && break; done
test -f /Volumes/HACKOS/install.sh

export HACKOS_TEST_RESULT="$work/result"
if printf 'hackOS Target\n' | bash /Volumes/HACKOS/install.sh; then echo "A 200 MB volume was accepted"; exit 1; fi
printf 'hackOS Target\n' | HACKOS_SKIP_SPACE=1 bash /Volumes/HACKOS/install.sh

target="/Volumes/hackOS Target/hackOS-Installer/Install macOS Test.app"
test "$(cat "$work/result")" = "$target/Contents/MacOS/InstallAssistant"
cmp "$target/Contents/SharedSupport/SharedSupport.dmg" "$work/InstallAssistant.pkg"
echo "The offline script unpacked and started the installer."

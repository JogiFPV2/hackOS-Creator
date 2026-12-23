#!/bin/bash
# hackOS Creator: starts the full macOS installer from the Terminal of macOS
# Recovery, without an internet connection. It never erases a volume; prepare
# the target in Disk Utility first (APFS, GUID partition map).
#
# The method (unpack the app from InstallAssistant.pkg and use the package
# itself as SharedSupport.dmg) is the one described by corpnewt's UnPlugged.

# 45 GB for macOS and its installer, in KB; copying the package needs more.
NEED_KB=45000000

here="$(cd "$(dirname "$0")" && pwd -P)"
pkg="$here/InstallAssistant.pkg"

say() { printf '%s\n' "$1"; [ -z "$2" ] || printf '  PL: %s\n' "$2"; }
die() { printf '\n'; say "ERROR: $1" "$2"; exit 1; }

# Available KB on a volume: the column before "NN%" in the last line of df.
free_kb() {
  local previous=0 word
  for word in $(df -Pk "$1" 2>/dev/null | tail -n 1); do
    case "$word" in [0-9]*%) echo "$previous"; return ;; esac
    previous="$word"
  done
  echo 0
}

[ -f "$pkg" ] || die "InstallAssistant.pkg is not next to this script." "Obok skryptu nie ma pliku InstallAssistant.pkg."
command -v pkgutil >/dev/null 2>&1 || die "Run this script in macOS Recovery." "Uruchom ten skrypt w macOS Recovery."

volumes=()
for path in /Volumes/*; do
  [ -d "$path" ] && [ ! -L "$path" ] || continue
  [ "$path" != "$here" ] || continue
  info="$(diskutil info "$path" 2>/dev/null)"
  case "$info" in *"Type (Bundle):"*apfs*) ;; *) continue ;; esac
  case "${path##*/}" in "macOS Base System" | Preboot | Recovery | Update | VM | *" - Data") continue ;; esac
  # Writable?
  probe="$path/.hackos-$$"
  mkdir "$probe" 2>/dev/null || continue
  rmdir "$probe"
  volumes+=("$path")
done
if [ "${#volumes[@]}" -eq 0 ]; then
  die "No APFS volume found. Open Disk Utility, create an APFS volume for macOS, then run this script again." \
      "Brak woluminu APFS. W Narzedziu dyskowym utworz wolumin APFS dla macOS i uruchom skrypt ponownie."
fi

printf '\n'
say "Volumes:" "Woluminy:"
i=1
for path in "${volumes[@]}"; do
  printf '  %d. %s (%d GB free)\n' "$i" "${path##*/}" "$(($(free_kb "$path") / 1000000))"
  i=$((i + 1))
done
printf '\n'
say "Type the number of the volume for macOS and press Enter:" "Wpisz numer woluminu dla macOS i nacisnij Enter:"
target=
IFS= read -r answer || exit 1
i=1
for path in "${volumes[@]}"; do
  if [ "$answer" = "$i" ] || [ "$answer" = "${path##*/}" ]; then target="$path"; break; fi
  i=$((i + 1))
done
[ -n "$target" ] || die "There is no such volume." "Nie ma takiego woluminu."

free="$(free_kb "$target")"
if [ "$free" -lt "$NEED_KB" ] && [ -z "$HACKOS_SKIP_SPACE" ]; then
  die "$((NEED_KB / 1000000)) GB of free space are needed on ${target##*/}." "Na ${target##*/} potrzeba $((NEED_KB / 1000000)) GB wolnego miejsca."
fi

# Leftovers of an earlier run of this script.
work="$target/hackOS-Installer"
rm -rf "$work"
mkdir "$work" || die "Cannot write to ${target##*/}." "Nie mozna zapisac na ${target##*/}."

say "Unpacking the installer. This takes several minutes." "Rozpakowywanie instalatora. To potrwa kilka minut."
pkgutil --expand-full "$pkg" "$work/package" || die "The package could not be unpacked." "Nie udalo sie rozpakowac pakietu."
app="$(find "$work/package" -type d -name 'Install*.app' -prune | head -n 1)"
[ -n "$app" ] || die "The package has no installer app." "W pakiecie nie ma instalatora."
name="${app##*/}"
mv "$app" "$work/$name" || die "The installer app could not be moved." "Nie udalo sie przeniesc instalatora."
rm -rf "$work/package"

support="$work/$name/Contents/SharedSupport"
mkdir -p "$support" && rm -f "$support/SharedSupport.dmg"
pkg_kb=$(($(wc -c <"$pkg") / 1024))
if [ "$(free_kb "$target")" -gt $((NEED_KB + pkg_kb)) ]; then
  say "Copying the system files. This takes a while." "Kopiowanie plikow systemu. To chwile potrwa."
  cp "$pkg" "$support/SharedSupport.dmg" || die "Copying failed." "Kopiowanie nie powiodlo sie."
else
  ln -s "$pkg" "$support/SharedSupport.dmg" || die "Linking failed." "Nie udalo sie utworzyc dowiazania."
fi

run="$(find "$work/$name/Contents/MacOS" -type f -name 'Install*' | head -n 1)"
[ -n "$run" ] || die "The installer app is incomplete." "Instalator jest niekompletny."
printf '\n'
say "Starting $name. Keep this window open; choose ${target##*/} in the installer." \
    "Uruchamianie $name. Nie zamykaj tego okna; w instalatorze wybierz ${target##*/}."
exec "$run"

#!/usr/bin/env bash
# Pack the source of the GPL and LGPL programs on the boot CD, GRUB and TCC, in the versions
# that are on it. GRUB comes from the installed Ubuntu packages, so its source is the Ubuntu
# source package of the same version, checked against the sums in its .dsc file.
#
# usage: third_party_sources.sh <tcc source folder> <tcc commit> <output.tar.gz>
set -euo pipefail
tcc=$(realpath "$1") commit=$2 out=$(realpath -m "$3")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
top=$work/VenusOS-sources
mkdir -p "$top/grub" "$top/tcc"

# The BIOS and UEFI parts of GRUB may come from different source packages.
dpkg-query -W -f='${source:Package} ${source:Version}\n' \
  grub-common grub2-common grub-pc-bin grub-efi-amd64-bin | sort -u > "$work/packages"
while read -r name version; do
  url=https://launchpad.net/ubuntu/+archive/primary/+sourcefiles/$name/$version
  mkdir -p "$top/grub/$name-$version" && cd "$top/grub/$name-$version"
  dsc=${name}_${version#*:}.dsc
  curl -fsSL --retry 3 -o "$dsc" "$url/$dsc"
  awk '/^Checksums-Sha256:/ {on=1; next} /^[^ ]/ {on=0} on {print $1 "  " $3}' "$dsc" > "$work/sums"
  while read -r _ file; do curl -fsSL --retry 3 -o "$file" "$url/$file"; done < "$work/sums"
  sha256sum -c "$work/sums"
done < "$work/packages"
cd "$work"

git -C "$tcc" archive --prefix="tinycc-$commit/" "$commit" | gzip -9 > "$top/tcc/tinycc-$commit.tar.gz"

cat > "$top/README.txt" <<TXT
The source of the GPL and LGPL programs on VenusOS's boot CD.

grub/  GRUB (GPL 3 or later): the Ubuntu source packages the GRUB files on the CD were built
       from. Unpack one with: dpkg-source -x <name>.dsc
tcc/   TCC (LGPL 2.1), unchanged, at commit $commit. VenusOS's Makefile (the tcc target)
       has the commands that build it.
TXT
tar -C "$work" --owner=0 --group=0 -czf "$out" VenusOS-sources
echo "$out: $(du -h "$out" | cut -f1)"

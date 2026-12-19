#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
hash(){ sha256sum <"$1"|cut -d' ' -f1; }
code=$(LC_ALL=C; export LC_ALL; sha256sum Cargo.toml Cargo.lock rust-toolchain.toml src/* |sha256sum|cut -d' ' -f1)
cfg=$(hash hangar.cfg)
printf '%s %s\n' "$code" "$cfg" >installed.txt
if [[ ${1:-} == stamp ]];then exit;fi
target/release/hangar07 --check-config hangar.cfg
gzip -n -2 -c target/release/hangar07 >hangar07.gz
printf 'H07v1 %s %s %s\n' "$code" "$(hash hangar07.gz)" "$cfg" >release.txt

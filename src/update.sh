set -eu -o pipefail
umask 077
export GH_PROMPT_DISABLED=1 GH_NO_UPDATE_NOTIFIER=1 GH_HOST=github.com
fail(){ echo "$1"; exit 1; }
[[ -f repo.txt ]] || fail 'Zuerst einrichten.sh ausfuehren'
read -r repo <repo.txt || true
[[ "$repo" =~ ^[a-zA-Z0-9-]+/[A-Za-z0-9._-]+$ ]] || fail 'repo.txt pruefen'
gh="$PWD/gh"
if [[ ! -x "$gh" ]]; then gh=$(command -v gh) || fail 'GitHub CLI fehlt'; fi
exec 8>.patch.lock
flock -n 8 || fail 'Update laeuft im zweiten Fenster'
stage=$(mktemp -d ./.patch.XXXXXXXX)
trap 'rm -rf -- "$stage"' EXIT
get(){ "$gh" release download "$tag" -R "$repo" -p "$1" -O "$stage/$1"; }
hash(){ sha256sum <"$1" | cut -d' ' -f1; }
tag=$("$gh" release view -R "$repo" --json tagName --jq .tagName) || fail 'Kein Release oder GitHub-Zugriff fehlt'
[[ "$tag" =~ ^h07-[0-9]+-[0-9]+$ ]] || fail 'Unbekanntes Release'
get release.txt || fail 'Manifest fehlt'
read -r spec code bin cfg <"$stage/release.txt"
[[ $spec == H07v1 && $code =~ ^[a-f0-9]{64}$ && $bin =~ ^[a-f0-9]{64}$ && $cfg =~ ^[a-f0-9]{64}$ ]] || fail 'Manifest ungueltig'
oldcode= oldcfg=
if [[ -f installed.txt ]]; then read -r oldcode oldcfg < installed.txt || true; fi
if [[ $code == "$oldcode" && $cfg == "$oldcfg" ]]; then
 if [[ $(stat -Lc '%d:%i' ./hangar07) != "$1" ]]; then echo RESTART;else echo 'Bereits aktuell';fi
 exit 0
fi
if [[ $cfg != "$oldcfg" ]];then
 get hangar.cfg || fail 'Konfiguration fehlt'
 [[ $(hash "$stage/hangar.cfg") == "$cfg" ]] || fail 'Konfiguration beschaedigt'
fi
if [[ $code != "$oldcode" ]];then
 get hangar07.gz || fail 'Download fehlgeschlagen'
 [[ $(hash "$stage/hangar07.gz") == "$bin" ]] || fail 'Pruefsumme falsch'
 gzip -dc "$stage/hangar07.gz" >"$stage/hangar07" || fail 'Entpacken fehlgeschlagen'
 chmod 755 "$stage/hangar07"
 "$stage/hangar07" --help >/dev/null || fail 'Build nicht kompatibel'
fi
target=./hangar07
if [[ -f "$stage/hangar07" ]];then target="$stage/hangar07";fi
if [[ -f "$stage/hangar.cfg" ]];then
 "$target" --check-config "$stage/hangar.cfg" || fail 'Konfiguration abgelehnt'
fi
printf '%s %s\n' "$code" "$cfg" > "$stage/installed.txt"
for f in hangar07 hangar.cfg installed.txt;do
 if [[ -f "$stage/$f" && -f "$f" ]];then cp -p "$f" "$stage/$f.previous";mv -f "$stage/$f.previous" "$f.previous";fi
done
if [[ -f "$stage/hangar.cfg" ]];then mv -f "$stage/hangar.cfg" hangar.cfg;fi
if [[ -f "$stage/hangar07" ]];then mv -f "$stage/hangar07" hangar07;fi
mv -f "$stage/installed.txt" installed.txt
if [[ $(stat -Lc '%d:%i' ./hangar07) != "$1" ]];then echo RESTART;else echo 'Live-Update installiert';fi

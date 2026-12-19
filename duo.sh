#!/bin/sh
set -eu
cd "$(dirname "$0")"
./hangar07 &
host=$!
trap 'kill "$host" 2>/dev/null || true' EXIT
sleep 1
kill -0 "$host" || exit 1
./hangar07 127.0.0.1

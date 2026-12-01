#!/usr/bin/env bash
set -euo pipefail

usage() {
    echo 'Usage: build.sh <debian-bookworm|debian-trixie|ubuntu-22.04|ubuntu-24.04|ubuntu-26.04|ubuntu-26.10>'
}

if [[ $# != 1 ]]; then usage >&2; exit 2; fi
target=$1
case "$target" in
    debian-bookworm|debian-trixie) image="debian:${target#debian-}-slim" ;;
    ubuntu-22.04|ubuntu-24.04|ubuntu-26.04|ubuntu-26.10) image="ubuntu:${target#ubuntu-}" ;;
    -h|--help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
esac

root=$(cd -- "$(dirname -- "$0")" && pwd)
out="$root/dist/$target"
mkdir -p -- "$out"
docker buildx build --build-arg "BASE_IMAGE=$image" --build-arg "TARGET=$target" \
    --output "type=local,dest=$out" "$root"
echo "Packages in $out"

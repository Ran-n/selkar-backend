#!/bin/sh
# ------------------------------------------------------------------------------
#+ Authors: 	Ran# <ran.hash@proton.me>
#+ Created: 	2026/12/24 17:08:59.006898
#+ Revised: 	2026/12/24 20:49:21.892489
# ------------------------------------------------------------------------------

# Puts a release of the web app on the server that also answers its /api (SELKAR_SITE_DIR=/opt/selkar-site/current).
#
# From your computer:
#   deploy-site.sh --host <ssh host> --zip <selkar-<version>-web.zip> [--public-key <file>]
# copies the zip, its .b3 and .minisig and this script to the host, then runs
#   deploy-site.sh --on-server <folder>
# there with sudo. That checks the BLAKE3 sum and the signature, unpacks the site beside the old one and switches to it.
# The service reads the files at each request, so it isn't restarted. The site before stays, to go back to:
#   ln -sfn releases/<version> /opt/selkar-site/current
#
# SELKAR_DEPLOY_ROOT, on the server only, is a prefix for every installed path (the tests use it).
set -eu

here=$(cd "$(dirname "$0")" && pwd)

fail() {
    echo "deploy-site.sh: $*" >&2
    exit 1
}

remote() {
    host=$1 zip=$2 key=$3
    for file in "$zip" "$zip.b3" "$zip.minisig" "$key"; do
        [ -f "$file" ] || fail "$file is missing"
    done
    folder=$(ssh -o BatchMode=yes "$host" mktemp -d /tmp/selkar-site-deploy.XXXXXX)
    scp -q -o BatchMode=yes "$zip" "$zip.b3" "$zip.minisig" "$here/deploy-site.sh" "$host:$folder/"
    scp -q -o BatchMode=yes "$key" "$host:$folder/release-key.pub"
    status=0
    ssh -o BatchMode=yes "$host" sudo sh "$folder/deploy-site.sh" --on-server "$folder" || status=$?
    ssh -o BatchMode=yes "$host" rm -rf -- "$folder"
    return "$status"
}

on_server() {
    folder=$1
    site="${SELKAR_DEPLOY_ROOT:-}/opt/selkar-site"
    zip=$(find "$folder" -maxdepth 1 -name 'selkar-*-web.zip')
    [ -f "$zip" ] || fail "no single selkar-<version>-web.zip in $folder"
    (cd "$folder" && b3sum --check "$(basename "$zip").b3") >/dev/null || fail "the BLAKE3 sum doesn't match"
    minisign -Vqm "$zip" -p "$folder/release-key.pub" || fail "the signature doesn't verify"
    release=$(basename "$zip" -web.zip | sed 's/^selkar-//')
    previous=$(readlink "$site/current" 2>/dev/null | sed 's|^releases/||' || true)
    install -d -m 0755 "$site/releases"
    rm -rf -- "$site/releases/$release.new"
    python3 -m zipfile -e "$zip" "$site/releases/$release.new"
    [ -f "$site/releases/$release.new/index.html" ] || fail "the zip holds no index.html"
    chmod -R u=rwX,go=rX "$site/releases/$release.new"
    rm -rf -- "$site/releases/$release"
    mv "$site/releases/$release.new" "$site/releases/$release"
    ln -sfn "releases/$release" "$site/current.new"
    mv -fT "$site/current.new" "$site/current"
    if [ "$previous" != "$release" ]; then
        for old in "$site/releases"/*; do
            name=$(basename "$old")
            [ "$name" = "$release" ] || [ "$name" = "$previous" ] || rm -rf -- "$old"
        done
    fi
    echo "deploy-site.sh: $release is served"
}

usage="usage: deploy-site.sh --host <host> --zip <file> [--public-key <file>]"
case "${1:-}" in
    --on-server) on_server "${2:?usage: deploy-site.sh --on-server <folder>}" ;;
    --host)
        [ "$#" -ge 4 ] || fail "$usage"
        [ "$3" = "--zip" ] || fail "$usage"
        key="$here/release-key.pub"
        [ "${5:-}" != "--public-key" ] || key=${6:?--public-key needs a file}
        remote "$2" "$4" "$key"
        ;;
    *) fail "$usage" ;;
esac

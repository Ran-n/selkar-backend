#!/usr/bin/env bash
# ------------------------------------------------------------------------------
#+ Authors: 	Ran# <ran.hash@proton.me>
#+ Created: 	2026/12/24 12:21:58.867066
#+ Revised: 	2026/12/24 17:56:02.843082
# ------------------------------------------------------------------------------

# The checks to run before every push to main: `bash packaging/ci.sh`, or one part of them.
# Without a part it runs the first three.
#
#   lint      format, and Clippy with warnings as errors
#   coverage  every test, under cargo-llvm-cov with the line gate; needs SELKAR_TEST_DATABASE_URL (docs/development.md)
#   audit     cargo audit: known vulnerabilities in Cargo.lock
# and, on Linux only:
#   scripts   the deploy scripts and the units, with shellcheck, minisign, b3sum and systemd
#   build     a static binary for this machine's architecture, with musl-gcc, into dist/
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

lint() {
    cargo fmt --all -- --check
    cargo clippy --locked --workspace --all-targets -- -D warnings
}

coverage() {
    # sqlx's test macro reads DATABASE_URL
    DATABASE_URL="${SELKAR_TEST_DATABASE_URL:?set it to a PostgreSQL server where databases may be created}" cargo coverage
}

scripts() {
    shellcheck -s sh packaging/linux/*.sh
    shellcheck packaging/ci.sh
    units
    sh packaging/linux/test-deploy.sh
}

# systemd-analyze checks that what a unit names exists, so stand-ins are installed on the runner.
units() {
    id selkar_backend >/dev/null 2>&1 || sudo useradd --system --no-create-home selkar_backend
    sudo install -d /opt/selkar-backend/current /etc/selkar-backend
    sudo install -m 0755 /bin/true /opt/selkar-backend/current/selkar-backend
    sudo install -m 0755 packaging/linux/backup.sh /opt/selkar-backend/backup.sh
    sudo touch /etc/selkar-backend/env
    systemd-analyze verify packaging/linux/selkar-backend.service \
        packaging/linux/selkar-backend-backup.service packaging/linux/selkar-backend-backup.timer
}

build() {
    local arch version asset
    arch=$(uname -m)
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
    asset="selkar-backend-$version-linux-$arch-portable"
    rustup target add "$arch-unknown-linux-musl"
    cargo build --locked --release --target "$arch-unknown-linux-musl" --bin selkar-backend
    mkdir -p dist
    cp "target/$arch-unknown-linux-musl/release/selkar-backend" "dist/$asset"
    [ "$("dist/$asset" --version)" = "selkar-backend $version" ]
    if [[ $(ldd "dist/$asset" 2>&1) == *"=>"* ]]; then
        echo "ci.sh: dist/$asset is not static" >&2
        exit 1
    fi
    (cd dist && b3sum "$asset" >"$asset.b3" && b3sum --check "$asset.b3")
}

case "${1:-all}" in
    lint) lint ;;
    coverage) coverage ;;
    audit) cargo audit ;;
    scripts) scripts ;;
    build) build ;;
    all) lint; coverage; cargo audit ;;
    *) echo "usage: bash packaging/ci.sh [lint | coverage | audit | scripts | build]" >&2; exit 2 ;;
esac

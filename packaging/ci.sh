#!/usr/bin/env bash
# ------------------------------------------------------------------------------
#+ Authors: 	Ran# <ran.hash@proton.me>
#+ Created: 	2026/12/24 12:21:58.867066
#+ Revised: 	2026/12/24 12:21:58.867066
# ------------------------------------------------------------------------------

# The checks to run before every push to main: `bash packaging/ci.sh`, or one part of them.
#
#   lint      format, and Clippy with warnings as errors
#   coverage  every test, under cargo-llvm-cov with the line gate; needs SELKAR_TEST_DATABASE_URL (docs/development.md)
#   audit     cargo audit: known vulnerabilities in Cargo.lock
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

case "${1:-all}" in
    lint) lint ;;
    coverage) coverage ;;
    audit) cargo audit ;;
    all) lint; coverage; cargo audit ;;
    *) echo "usage: bash packaging/ci.sh [lint | coverage | audit]" >&2; exit 2 ;;
esac

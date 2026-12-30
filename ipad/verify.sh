#!/bin/sh
set -eu
cd "$(dirname "$0")"
export IRISM_PREBUILT=1
case "${1:-verify}" in
    verify|smoke) exec sh ipad/build.sh "${1:-verify}" "$PWD/four-studies.irsp" ;;
    doctor|mac|sim|device|all) exec sh ipad/build.sh "$1" ;;
    *) echo 'Usage: sh verify.sh [doctor|mac|sim|smoke|device|all|verify]' >&2; exit 2 ;;
esac

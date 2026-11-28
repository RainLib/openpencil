#!/usr/bin/env bash
# Keep repeated verification builds in one existing workspace target.
set -euo pipefail

workspace=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
cd "$workspace"

verify_target="${CARGO_TARGET_DIR:-${CARGO_BUILD_TARGET_DIR:-$workspace/target}}"
# Cargo's explicit --target-dir wins over the environment. Keep its internal
# build directory aligned with that target as well.
take_target=false
for arg in "$@"; do
  if [[ "$take_target" == true ]]; then
    verify_target="$arg"
    take_target=false
    continue
  fi
  case "$arg" in
    --) break ;;
    --target-dir) take_target=true ;;
    --target-dir=*) verify_target="${arg#--target-dir=}" ;;
  esac
done
case "$verify_target" in
  /*) ;;
  *) verify_target="$workspace/$verify_target" ;;
esac
export CARGO_TARGET_DIR="$verify_target"
export CARGO_BUILD_BUILD_DIR="$verify_target"

# Keep the verification profile consistent across builds. Interactive
# debugger and cargo-watch sessions can continue to use Cargo directly.
export CARGO_INCREMENTAL=0
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_PROFILE_TEST_DEBUG=0

exec cargo "$@"

#!/usr/bin/env bash
# Diagnostic-only substitution of two m148 objects. Never edit the original
# archive, neither private runtime flags nor app build options are set here.
set -euo pipefail

if [[ $# != 3 ]]; then
  printf '%s\n' 'Usage: bash skia-restore-native-controls.sh SKIA_SOURCE_DIR ORIGINAL_LIBSKIA_A RECEIPTS' >&2
  exit 2
fi

skia_src=$1
skia_archive=$2
receipts=$3
probe_dir=$(cd "$(dirname "$0")" && pwd)
obj="$receipts/native-objects"
mkdir -p "$obj"
r47_clangxx="${OP_R47_CLANGXX:-clang++}"
flags=(-std=c++20 -O2 -DNDEBUG -I "$skia_src")

"$r47_clangxx" "${flags[@]}" -c "$skia_src/src/core/SkBlitRow_opts.cpp" -o "$obj/row-default.o"
# Keep the arm64 support headers intact. Switch only the row dispatcher
# after SkVx and SkFeatures have established the platform types.
printf '%s\n' '#include "src/base/SkVx.h"' '#undef SK_ARM_HAS_NEON' \
  '#include "src/core/SkBlitRow_opts.cpp"' > "$obj/row-portable.cpp"
"$r47_clangxx" "${flags[@]}" -c "$obj/row-portable.cpp" -o "$obj/row-portable.o"
"$r47_clangxx" "${flags[@]}" -c "$skia_src/src/core/SkOpts.cpp" -o "$obj/pipeline-default.o"
"$r47_clangxx" "${flags[@]}" -DSKRP_CPU_SCALAR \
  -c "$skia_src/src/core/SkOpts.cpp" -o "$obj/pipeline-scalar.o"

run_arm() {
  local label=$1 row=$2 pipeline=$3
  "$r47_clangxx" "${flags[@]}" "$probe_dir/skia-restore-probe.cpp" "$obj/$row.o" "$obj/$pipeline.o" \
    "$skia_archive" -lz -framework CoreFoundation -framework CoreGraphics -framework CoreText \
    -framework ApplicationServices -framework OpenGL -Wl,-map,"$obj/$label.map" \
    -o "$obj/$label"
  python3 "$probe_dir/skia-restore-control.py" run "$receipts" "$label" "$obj/$label"
}

run_arm native-rebuilt row-default pipeline-default
run_arm native-portable-row row-portable pipeline-default
run_arm native-scalar-pipeline row-default pipeline-scalar
run_arm native-both row-portable pipeline-scalar

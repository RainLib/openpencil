#!/usr/bin/env bash
# Same compressor/feature filtering as the repo gate, with no Cargo job.
set -euo pipefail
input="${1:?Usage: bundle-size.sh /staged/op_host_web_bg.wasm /scratch/output}"
out="${2:?Choose a new scratch output}"
opt="${R77_WASM_OPT:-wasm-opt}"
mkdir "$out"
features=()
help="$("$opt" --help)"
for flag in --enable-bulk-memory --enable-bulk-memory-opt --enable-nontrapping-float-to-int; do
  if printf '%s\n' "$help" | grep -Fq -- "$flag"; then features+=("$flag"); fi
done
artifact="$out/op_host_web_bg.opt.wasm"
"$opt" "${features[@]}" -Oz --converge "$input" -o "$artifact"
gzip -c "$artifact" | wc -c | tr -d ' ' >"$out/gzip.txt"
node -e '
const {readFileSync,statSync}=require("node:fs");
const [raw,opt,gzip,version]=process.argv.slice(1);
const packed=Number(readFileSync(gzip,"utf8")),ceiling=6291456;
WebAssembly.compile(readFileSync(raw)).then(mod=>{
  const imports=WebAssembly.Module.imports(mod).filter(i=>i.module==="env").length;
  console.log(JSON.stringify({version,raw:statSync(raw).size,optimized:statSync(opt).size,gzip:packed,
    ceiling,remaining:ceiling-packed,envImports:imports},null,2));
  if(packed>ceiling||imports>0)process.exitCode=1;
}).catch(e=>{console.error(e);process.exitCode=1;});
' "$input" "$artifact" "$out/gzip.txt" "$("$opt" --version)"

#!/usr/bin/env bash
# Build the thin browser host against the current local Rust simulation, never a remote checkout.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
TOOLCHAIN="${LPW_WEB_TOOLCHAIN:-1.99.1}"
LOCKED_WBG=$(python3 - <<'PY'
import tomllib
from pathlib import Path
lock = tomllib.loads(Path("apps/world_web/Cargo.lock").read_text())
for pkg in lock.get("package", []):
    if pkg.get("name") == "wasm-bindgen":
        print(pkg["version"])
        break
PY
)
[ "$(wasm-bindgen --version)" = "wasm-bindgen $LOCKED_WBG" ] || { echo "Requires wasm-bindgen-cli $LOCKED_WBG, matching the locked crate (found: $(wasm-bindgen --version))." >&2; exit 1; }
cargo +"$TOOLCHAIN" build --release --locked --target wasm32-unknown-unknown --manifest-path apps/world_web/Cargo.toml
TARGET=$(cargo +"$TOOLCHAIN" metadata --manifest-path apps/world_web/Cargo.toml --no-deps --format-version 1 | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')
mkdir -p dist-web/pkg
wasm-bindgen --target web --no-typescript --out-dir dist-web/pkg "$TARGET/wasm32-unknown-unknown/release/world_web.wasm"
cp apps/world_web/web/index.html apps/world_web/web/style.css apps/world_web/web/app.js apps/world_web/web/audio-worklet.js apps/world_web/web/manifest.webmanifest dist-web/
# Packaging metadata only. No game logic or content is generated outside Rust.
python3 - <<'PY'
from pathlib import Path
import hashlib,json,datetime,subprocess
root=Path.cwd(); dist=root/'dist-web'
def sha(b):return hashlib.sha256(b).hexdigest()
paths=[]
for folder in ['apps/world_web','crates','assets']:
    for p in (root/folder).rglob('*'):
        if p.is_file() and not {'target','__pycache__'}.intersection(p.parts) and p.suffix in {'.rs','.toml','.lock','.tsv','.html','.js','.css','.webmanifest'}:paths.append(p)
h=hashlib.sha256()
for p in sorted(paths):h.update(str(p.relative_to(root)).encode()+b'\0'+p.read_bytes()+b'\0')
source=h.hexdigest(); build=datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%SZ')+'-'+source[:12]
files={str(p.relative_to(dist)):{'bytes':p.stat().st_size,'sha256':sha(p.read_bytes())} for p in sorted(dist.rglob('*')) if p.is_file() and p.name!='build.json'}
manifest={'project':'living-pixel-world','version':'0.9.1-web','build_id':build,'source_sha256':source,'source_head':subprocess.check_output(['git','rev-parse','HEAD']).decode().strip(),'files':files}
(dist/'build.json').write_text(json.dumps(manifest,ensure_ascii=False,indent=2)+'\n')
print(json.dumps({'build':build,'files':len(files),'wasm_bytes':files['pkg/world_web_bg.wasm']['bytes'],'source_sha256':source}))
PY

#!/usr/bin/env bash
# Publish only an already browser-verified build into this project's dedicated NAS route.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
REPORT="${1:-.remote-hosts-sync/web-port-20260911/local-browser-final/browser-report.json}"
python3 - "$REPORT" <<'PY'
import hashlib,json,sys
from pathlib import Path
m=json.loads(Path('dist-web/build.json').read_text());r=json.loads(Path(sys.argv[1]).read_text())
if not r['passed'] or len(r['cases'])<4 or any(not c['passed']or c.get('build_id')!=m['build_id']for c in r['cases']):raise SystemExit('Missing, failed or stale four-viewport browser acceptance')
h=hashlib.sha256();paths=[]
for folder in ['apps/world_web','crates','assets']:
 for p in Path(folder).rglob('*'):
  if p.is_file()and not {'target','__pycache__'}.intersection(p.parts)and p.suffix in {'.rs','.toml','.lock','.tsv','.html','.js','.css','.webmanifest'}:paths.append(p)
for p in sorted(paths):h.update(str(p).encode()+b'\0'+p.read_bytes()+b'\0')
if h.hexdigest()!=m['source_sha256']:raise SystemExit('Sources changed after build: rebuild and verify before deployment')
for name,info in m['files'].items():
 b=(Path('dist-web')/name).read_bytes()
 if hashlib.sha256(b).hexdigest()!=info['sha256']:raise SystemExit('Build artifact changed: '+name)
print('Browser evidence and source/artifact hashes verified:',m['build_id'])
PY
BUILD=$(python3 -c 'import json;print(json.load(open("dist-web/build.json"))["build_id"])')
OUT=.remote-hosts-sync/web-port-20260911
ARCHIVE="$OUT/$BUILD.tar.gz"
COPYFILE_DISABLE=1 tar -czf "$ARCHIVE" -C dist-web index.html style.css app.js manifest.webmanifest build.json pkg
HASH=$(shasum -a 256 "$ARCHIVE" | awk '{print $1}')
if nc -z -G 2 192.168.2.200 22 2>/dev/null; then HOST=192.168.2.200; PORT=22; else HOST=hackerlife.fun; PORT=222; fi
SSH=(ssh -p "$PORT" -o BatchMode=yes -o StrictHostKeyChecking=yes -o ConnectTimeout=10 "root@$HOST")
REMOTE="/tmp/living-pixel-world-$BUILD.tar.gz"
"${SSH[@]}" "umask 077; set -C; cat > '$REMOTE'" < "$ARCHIVE"
"${SSH[@]}" python3 - "$REMOTE" "$HASH" < tools/nas-publish-web.py > "$OUT/nas-deployment.json"
cat "$OUT/nas-deployment.json"
URL=https://games.hackerlife.fun:8443/living-pixel-world/
curl -4 --fail --location --retry 2 --retry-delay 1 --retry-connrefused --retry-max-time 90 --connect-timeout 10 --max-time 60 --silent --show-error "$URL" -o "$OUT/public-index.html"
python3 - <<'PY'
from pathlib import Path
import hashlib,json
p=Path('.remote-hosts-sync/web-port-20260911');r=json.loads((p/'nas-deployment.json').read_text());got=hashlib.sha256((p/'public-index.html').read_bytes()).hexdigest()
if got!=r['entry_sha256']:raise SystemExit('Public entry differs from installed build; do not claim verified publication')
print('Public entry SHA-256 verified:',got)
PY

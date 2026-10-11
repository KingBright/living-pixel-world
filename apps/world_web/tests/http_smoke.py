#!/usr/bin/env python3
"""Read-only checks of exact public release bytes, MIME type, redirects and sibling availability."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
BASE='https://games.hackerlife.fun:8443'
def request(url):
    with tempfile.TemporaryDirectory(prefix='lpw-http-') as d:
        body=Path(d)/'body';headers=Path(d)/'headers'
        r=subprocess.run(['curl','-4','--silent','--show-error','--retry','2','--retry-delay','1','--retry-connrefused','--retry-max-time','90','--connect-timeout','10','--max-time','60','-D',str(headers),'-o',str(body),'-w','%{http_code}',url],capture_output=True,text=True)
        if r.returncode:raise RuntimeError('HTTP transport failed: '+r.stderr)
        fields={}
        for line in headers.read_text().splitlines():
            if ':' in line:
                k,v=line.split(':',1);fields[k.strip().lower()]=v.strip()
        return int(r.stdout),fields,body.read_bytes()
def run(out):
    manifest=json.loads((ROOT/'dist-web/build.json').read_text());receipt=json.loads((ROOT/'.remote-hosts-sync/web-port-20260911/nas-deployment.json').read_text())
    if receipt['build_id']!=manifest['build_id']:raise RuntimeError('Receipt and local build differ')
    release=BASE+'/living-pixel-world/releases/'+manifest['build_id']+'/'
    results=[]
    for name,meta in manifest['files'].items():
        status,headers,data=request(release+name);digest=hashlib.sha256(data).hexdigest()
        if status!=200 or len(data)!=meta['bytes'] or digest!=meta['sha256']:raise RuntimeError('Public resource mismatch: '+name)
        if name.endswith('.wasm') and not headers.get('content-type','').startswith('application/wasm'):raise RuntimeError('Incorrect WASM MIME type')
        results.append({'path':name,'status':status,'bytes':len(data),'sha256':digest,'content_type':headers.get('content-type')})
    status,headers,index=request(BASE+'/living-pixel-world/')
    if status!=200 or hashlib.sha256(index).hexdigest()!=receipt['entry_sha256']:raise RuntimeError('Stable public entry differs')
    status,headers,_=request(BASE+'/living-pixel-world')
    if status!=308 or not headers.get('location','').endswith('/living-pixel-world/'):raise RuntimeError('Missing safe trailing-slash redirect')
    for path in ['/living-pixel-world/asset-that-does-not-exist-acceptance.wasm','/living-pixel-world/.lpw-project.json']:
        status,_,_=request(BASE+path)
        if status!=404:raise RuntimeError('Unknown or hidden resource did not return 404: '+path)
    siblings=[]
    for path in ['/hilda/','/pixel-forge/']:
        status,_,_=request(BASE+path)
        if status!=200:raise RuntimeError('Existing game is not responding: '+path)
        siblings.append({'path':path,'status':status})
    report={'passed':True,'build_id':manifest['build_id'],'url':BASE+'/living-pixel-world/','resources':results,'stable_entry_verified':True,'redirect_308':True,'missing_and_private_files_404':True,'existing_game_responses':siblings}
    out.write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n');print(json.dumps(report,ensure_ascii=False))
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--out',required=True);a=p.parse_args();run(Path(a.out))

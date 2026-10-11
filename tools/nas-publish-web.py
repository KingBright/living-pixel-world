#!/usr/bin/env python3
"""NAS deployment infrastructure. Only this game's directory and one scoped Caddy route change."""
import fcntl,hashlib,json,os,re,shutil,subprocess,sys,tarfile,tempfile,time
from pathlib import Path,PurePosixPath
ROOT=Path('/volume1/web/games/living-pixel-world')
CONFIG=Path('/etc/caddy/Caddyfile')
CADDY='/usr/local/bin/caddy'
ROUTE='/living-pixel-world/'
def sha(data):return hashlib.sha256(data).hexdigest()
def atomic(path,data,mode=0o644):
    fd,name=tempfile.mkstemp(prefix='.'+path.name+'-',dir=str(path.parent))
    try:
        with os.fdopen(fd,'wb') as f:f.write(data);f.flush();os.fsync(f.fileno())
        os.chmod(name,mode);os.replace(name,str(path))
    finally:
        if os.path.exists(name):os.unlink(name)
def sibling_hashes():
    result={}
    for base in [Path('/volume1/web/games'),Path('/var/www/games')]:
        for p in base.glob('*/index.html'):
            if p.parent!=ROOT and p.is_file():result[str(p)]=sha(p.read_bytes())
    return result
def candidate_route(build):
    before=CONFIG.read_bytes();text=before.decode();start=text.find('games.hackerlife.fun {')
    if start<0:raise RuntimeError('Exact games domain block not found; nothing changed')
    fallback=text.find('\thandle {\n\t\treverse_proxy 127.0.0.1:18081 {',start)
    if fallback<0:raise RuntimeError('Known fallback not found; configuration unchanged')
    marker='handle_path /living-pixel-world/*'
    if marker in text[start:fallback]:
        if 'root * '+str(ROOT) not in text[start:fallback]:raise RuntimeError('Path already owned by another root')
        return None
    if '/living-pixel-world' in text:raise RuntimeError('Conflicting existing route; refusing to replace it')
    addition='\t@lpw_no_slash path /living-pixel-world\n\tredir @lpw_no_slash /living-pixel-world/ 308\n\n\thandle_path /living-pixel-world/* {\n\t\troot * '+str(ROOT)+'\n\t\theader Cache-Control "no-cache"\n\t\tfile_server {\n\t\t\thide .lpw-project.json .rollback .staging-*\n\t\t}\n\t}\n\n'
    after=(text[:fallback]+addition+text[fallback:]).encode()
    assert after.replace(addition.encode(),b'',1)==before
    fd,name=tempfile.mkstemp(prefix='.lpw-',suffix='.Caddyfile',dir=str(CONFIG.parent))
    with os.fdopen(fd,'wb') as f:f.write(after)
    result=subprocess.run([CADDY,'validate','--config',name,'--adapter','caddyfile'],stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    if result.returncode:os.unlink(name);raise RuntimeError('Candidate Caddy configuration failed validation; live config unchanged')
    return before,after,Path(name)
def publish(archive,expected):
    if sha(archive.read_bytes())!=expected:raise RuntimeError('Archive checksum mismatch')
    if ROOT.is_symlink():raise RuntimeError('Refusing a symlink deployment root')
    owner=ROOT/'.lpw-project.json'
    if ROOT.exists() and any(ROOT.iterdir()) and (not owner.is_file() or json.loads(owner.read_text()).get('project')!='living-pixel-world'):
        raise RuntimeError('Existing directory is not owned by this project; refusing to overwrite')
    config_mode=CONFIG.stat().st_mode&0o777
    siblings=sibling_hashes();ROOT.mkdir(parents=True,exist_ok=True)
    atomic(owner,b'{"project":"living-pixel-world"}\n');(ROOT/'releases').mkdir(exist_ok=True)
    stage=Path(tempfile.mkdtemp(prefix='.staging-',dir=str(ROOT)));candidate=None;config_changed=False
    old_index=(ROOT/'index.html').read_bytes() if (ROOT/'index.html').exists() else None
    old_current=(ROOT/'current.json').read_bytes() if (ROOT/'current.json').exists() else None
    try:
        seen=set()
        with tarfile.open(str(archive),'r:gz') as tar:
            for m in tar.getmembers():
                p=PurePosixPath(m.name)
                if p.is_absolute() or '..' in p.parts or str(p) in seen or not(m.isfile()or m.isdir()):raise RuntimeError('Unsafe or duplicate archive entry')
                seen.add(str(p))
                if m.size>32*1024*1024:raise RuntimeError('Oversized artifact')
                if m.isdir():(stage/str(p)).mkdir(parents=True,exist_ok=True)
                else:
                    dest=stage/str(p);dest.parent.mkdir(parents=True,exist_ok=True)
                    with tar.extractfile(m) as src:dest.write_bytes(src.read())
        manifest=json.loads((stage/'build.json').read_text());build=manifest['build_id']
        if manifest.get('project')!='living-pixel-world' or not re.fullmatch(r'[0-9TZ]+-[0-9a-f]{12}',build):raise RuntimeError('Wrong project or invalid build id')
        expected_files=set(manifest['files'])|{'build.json'}
        actual_files={str(p.relative_to(stage))for p in stage.rglob('*')if p.is_file()}
        if expected_files!=actual_files:raise RuntimeError('Manifest differs from extracted files')
        for name,info in manifest['files'].items():
            p=stage/name;data=p.read_bytes()
            if len(data)!=info['bytes']or sha(data)!=info['sha256']:raise RuntimeError('Artifact hash mismatch: '+name)
        for p in [stage]+list(stage.rglob('*')):os.chmod(str(p),0o755 if p.is_dir() else 0o644)
        release=ROOT/'releases'/build
        if release.exists():
            if (release/'build.json').read_bytes()!=(stage/'build.json').read_bytes():raise RuntimeError('Immutable release already exists with different contents')
            for name,info in manifest['files'].items():
                if sha((release/name).read_bytes())!=info['sha256']:raise RuntimeError('Existing release changed')
        else:os.rename(str(stage),str(release))
        index=(release/'index.html').read_text()
        if index.count('<head>')!=1:raise RuntimeError('Entry is missing a unique head')
        index=index.replace('<head>','<head>\n<base href="'+ROUTE+'releases/'+build+'/">',1).encode()
        if old_current is not None and json.loads(old_current).get('build_id')==build:
            if old_index!=index:raise RuntimeError('Current entry changed outside this release; refusing to replace it')
            receipt=json.loads(old_current);receipt['already_current']=True
            print(json.dumps(receipt));archive.unlink();return
        candidate=candidate_route(build)
        rollback=ROOT/'.rollback';rollback.mkdir(exist_ok=True)
        if old_index is not None:atomic(rollback/(build+'.index.html'),old_index)
        if old_current is not None:atomic(rollback/(build+'.current.json'),old_current)
        if candidate:
            before,after,temp=candidate
            if CONFIG.read_bytes()!=before:raise RuntimeError('Caddyfile changed concurrently; not replaced')
            backup=CONFIG.with_name('Caddyfile.before-lpw-'+build)
            with backup.open('xb') as f:f.write(before)
            os.chmod(str(backup),config_mode)
            os.chmod(str(temp),CONFIG.stat().st_mode&0o777);os.replace(str(temp),str(CONFIG));config_changed=True
            if subprocess.run(['systemctl','reload','caddy'],stdout=subprocess.PIPE,stderr=subprocess.STDOUT).returncode:raise RuntimeError('Caddy reload failed')
        if sibling_hashes()!=siblings:raise RuntimeError('An existing game changed during publication; refusing to switch the LPW entry')
        receipt={'project':'living-pixel-world','version':manifest['version'],'build_id':build,'source_sha256':manifest['source_sha256'],'entry_sha256':sha(index),'release_path':str(release),'url':'https://games.hackerlife.fun:8443/living-pixel-world/','route_added':bool(candidate),'other_game_entry_hashes_unchanged':True,'other_game_entry_hashes':siblings,'previous':json.loads(old_current)['build_id']if old_current else None,'published_at':int(time.time())}
        atomic(ROOT/'current.json',(json.dumps(receipt,indent=2)+'\n').encode());atomic(ROOT/'index.html',index)
        if sibling_hashes()!=siblings:raise RuntimeError('Existing game changed before final readback')
        print(json.dumps(receipt));archive.unlink()
    except Exception:
        for name,old in [('index.html',old_index),('current.json',old_current)]:
            p=ROOT/name
            if old is not None:atomic(p,old)
            elif p.exists():p.unlink()
        if config_changed and candidate and CONFIG.read_bytes()==candidate[1]:
            atomic(CONFIG,candidate[0],config_mode);subprocess.run(['systemctl','reload','caddy'],stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        raise
    finally:
        if stage.exists():shutil.rmtree(str(stage))
        if candidate and candidate[2].exists():candidate[2].unlink()
if __name__=='__main__':
    try:
        with open('/tmp/living-pixel-world-publish.lock','a') as lock:
            fcntl.flock(lock.fileno(),fcntl.LOCK_EX|fcntl.LOCK_NB);publish(Path(sys.argv[1]),sys.argv[2])
    except Exception as e:print('LPW publication failed: '+str(e),file=sys.stderr);sys.exit(1)

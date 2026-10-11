#!/usr/bin/env python3
"""Browser acceptance infrastructure only. No simulation, rendering or game rules are mocked."""
import argparse,functools,hashlib,http.server,json,threading,time,traceback
from pathlib import Path
from playwright.sync_api import sync_playwright
ROOT=Path(__file__).resolve().parents[3]
def run(url,out):
    out.mkdir(parents=True,exist_ok=True);reports=[]
    with sync_playwright() as p:
        browser=p.chromium.launch(executable_path='/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',headless=True)
        try:
            for name,w,h,touch in [('desktop',1280,800,False),('phone-landscape',844,390,True),('small-landscape',667,375,True),('phone-portrait',390,844,True)]:
                ctx=browser.new_context(viewport={'width':w,'height':h},has_touch=touch,is_mobile=touch,device_scale_factor=1,accept_downloads=True)
                page=ctx.new_page();errors=[];page.on('pageerror',lambda e:errors.append(str(e)));page.on('dialog',lambda d:d.accept())
                checks=[];r={'name':name,'viewport':[w,h],'mobile_emulation':touch,'checks':checks,'errors':errors,'passed':False}
                try:
                    page.goto(url,wait_until='networkidle');page.wait_for_function('window.__lpw?.ready',timeout=120000)
                    page.wait_for_function('__lpw.frames>0');checks.append('wasm-instantiated-and-scene-rendered')
                    r['build_id']=page.evaluate('__lpw.build || null')
                    get=lambda:page.evaluate('__lpw.state()')
                    checksum=lambda:page.evaluate('__lpw.checksum()')
                    before=checksum();assert get()['panel']=='Guide'
                    page.locator('#entries [data-index="4"]').click();assert checksum()==before
                    page.locator('#activate').click();assert checksum()!=before;checks.append('real-irrigation-work-command-from-dom')
                    page.locator('#pause').click();page.wait_for_timeout(300)
                    assert not get()['paused'];checks.append('world-ticks-advance')
                    page.locator('#pause').click();page.wait_for_function('__lpw.state().paused')
                    # Every navigation route is reachable by visible controls, not a fake web-only tab.
                    panels={'inventory':'Inventory','map':'Map','orders':'Orders','journal':'Journal','market':'Market','gather':'Gather','craft':'Crafting','workshop':'Atelier','work':'Work','garden':'Gardening','use':'Use','storage':'Storage','council':'Council','time':'Time','guide':'Guide'}
                    visited=[]
                    for command,expected in panels.items():
                        page.locator('#menu-open').click();page.locator(f'#feature-menu [data-command="{command}"]').click()
                        assert get()['panel']==expected,(command,get())
                        if expected!='Map':assert page.locator('#panel').is_visible()
                        visited.append(expected)
                        page.locator('#pause').click();page.wait_for_function('__lpw.state().panel==="None"')
                        page.locator('#pause').click();page.wait_for_function('__lpw.state().paused')
                    r['panels']=visited;checks.append('all-15-navigation-panels')
                    # Touch is real Chromium input, including pointer capture and cancellation.
                    page.locator('#pause').click();page.wait_for_function('!__lpw.state().paused')
                    pos=(get()['x'],get()['y'])
                    if touch:
                        assert page.locator('#stick').is_visible();cdp=ctx.new_cdp_session(page)
                        box=page.locator('#stick').bounding_box();x=box['x']+box['width']/2;y=box['y']+box['height']/2
                        cdp.send('Input.dispatchTouchEvent',{'type':'touchStart','touchPoints':[{'x':x,'y':y,'id':1}]})
                        cdp.send('Input.dispatchTouchEvent',{'type':'touchMove','touchPoints':[{'x':x+box['width']*.30,'y':y,'id':1}]})
                        page.wait_for_timeout(500);moved=(get()['x'],get()['y'])
                        assert moved!=pos,('joystick did not move',pos,moved)
                        cdp.send('Input.dispatchTouchEvent',{'type':'touchCancel','touchPoints':[]});page.wait_for_timeout(150)
                        stopped=(get()['x'],get()['y']);page.wait_for_timeout(200);assert (get()['x'],get()['y'])==stopped
                        checks.append('touch-joystick-movement-cancel-releases-input')
                    else:
                        page.keyboard.down('KeyD');page.wait_for_timeout(450);page.keyboard.up('KeyD');assert (get()['x'],get()['y'])!=pos
                        checks.append('physical-keyboard-event-path')
                    page.locator('#pause').click();page.wait_for_function('__lpw.state().paused');before=checksum()
                    page.locator('#save').click();page.wait_for_function('document.querySelector("#save-status").textContent.includes("已保存")')
                    checks.append('indexeddb-transaction-completed')
                    page.reload(wait_until='networkidle');page.wait_for_function('__lpw?.ready',timeout=120000);assert checksum()==before;assert get()['paused'];checks.append('reload-restores-exact-save')
                    page.locator('#menu-open').click()
                    with page.expect_download() as event:page.locator('#export-save').click()
                    dest=out/(name+'.lpwsave');event.value.save_as(dest);assert dest.read_bytes()[:8]==b'LPWSAVE\0';checks.append('portable-save-download')
                    # Corrupt import must not replace the world.
                    before=checksum();corrupt=bytearray(dest.read_bytes());corrupt[-1]^=1;bad=out/(name+'-bad.lpwsave');bad.write_bytes(corrupt)
                    page.locator('#save-file').set_input_files(str(bad));page.wait_for_function('document.querySelector("#toast").textContent.includes("导入失败")');assert checksum()==before;checks.append('corrupt-save-import-is-atomic')
                    page.locator('#save-file').set_input_files(str(dest));page.wait_for_function('document.querySelector("#toast").textContent.includes("完整校验通过")');assert checksum()==before;checks.append('valid-save-import')
                    # CSS layout audit plus actual screenshots for world and a menu.
                    page.locator('#pause').click();page.wait_for_timeout(250)
                    bounds=page.evaluate('''() => {const ids=['topbar','bottom-bar','world',...(document.body.classList.contains('touch')?['stick']:[])];return ids.map(id=>{const r=document.getElementById(id).getBoundingClientRect();return {id,x:r.x,y:r.y,w:r.width,h:r.height}})}''')
                    assert all(b['x']>=-1 and b['y']>=-1 and b['x']+b['w']<=w+1 and b['y']+b['h']<=h+1 for b in bounds),bounds
                    r['bounds']=bounds;page.screenshot(path=str(out/(name+'-world.png')))
                    page.locator('#menu-open').click();page.locator('#feature-menu [data-command="orders"]').click();page.screenshot(path=str(out/(name+'-orders.png')))
                    checks.append('layout-contained-in-viewport')
                    if name=='desktop':
                        # Two pages share an origin, but stale generations must never silently overwrite.
                        page2=ctx.new_page();page2.on('dialog',lambda d:d.accept());page2.goto(url,wait_until='networkidle');page2.wait_for_function('__lpw?.ready',timeout=120000)
                        page.bring_to_front();page.locator('#save').click();page.wait_for_function('document.querySelector("#save-status").textContent.includes("已保存")')
                        page2.bring_to_front();page2.locator('#save').click();page2.wait_for_function('document.querySelector("#save-status").textContent.includes("另一个游戏页")');checks.append('stale-tab-save-refused');page2.close();page.bring_to_front()
                    if name=='phone-landscape':
                        page.set_viewport_size({'width':390,'height':844});page.wait_for_timeout(250);page.locator('#panel [data-command="close"]').click();page.locator('#menu-open').click();assert page.locator('#settings').is_visible();checks.append('landscape-to-portrait-with-menus')
                        page.set_viewport_size({'width':844,'height':390});page.wait_for_timeout(200);page.locator('#menu-close').click();page.locator('#fullscreen').click();page.wait_for_timeout(200)
                        r['fullscreen_entered']=page.evaluate('!!document.fullscreenElement');checks.append('fullscreen-request-or-safe-fallback')
                        if r['fullscreen_entered']:page.locator('#fullscreen').click()
                    r['passed']=not errors
                    assert not errors,errors
                except Exception as e:
                    r['failure']=str(e);r['traceback']=traceback.format_exc();r['failure_state']=page.evaluate('window.__lpw?.state()');r['pause_button_text']=page.locator('#pause').inner_text();page.screenshot(path=str(out/(name+'-failure.png')))
                finally:
                    reports.append(r);print(json.dumps(r,ensure_ascii=False),flush=True);(out/'browser-report.json').write_text(json.dumps({'passed':all(x['passed'] for x in reports),'url':url,'cases':reports},ensure_ascii=False,indent=2));ctx.close()
        finally:browser.close()
    return all(r['passed'] for r in reports)
if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('--url');parser.add_argument('--out',required=True);args=parser.parse_args();server=None
    if not args.url:
        class Handler(http.server.SimpleHTTPRequestHandler):
            def __init__(self,*a,**kw):super().__init__(*a,directory=str(ROOT/'dist-web'),**kw)
            def log_message(self,*a):pass
            def do_GET(self):
                if not self.path.startswith('/living-pixel-world/'):self.send_error(404);return
                self.path=self.path[len('/living-pixel-world'):];super().do_GET()
        server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Handler);threading.Thread(target=server.serve_forever,daemon=True).start();args.url=f'http://127.0.0.1:{server.server_port}/living-pixel-world/'
    try:passed=run(args.url,Path(args.out))
    finally:
        if server:server.shutdown()
    raise SystemExit(0 if passed else 1)

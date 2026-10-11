// Browser platform only: DOM, pointer/keyboard input, Canvas, IndexedDB and Web Audio.
// All world updates, rendering, menus, costs, validation and save decoding stay in Rust/WASM.
import init, { BrowserGame } from './pkg/world_web.js';
const $ = id => document.getElementById(id);
const canvas=$('world'),ctx=canvas.getContext('2d',{alpha:false});
const names={Inventory:'背包与装备',Gather:'附近资源',Crafting:'制作配方',Market:'交易市场',Journal:'目标与日志',Storage:'储物容器',Map:'世界地图',Dialogue:'交谈',Council:'城镇议事',Gardening:'种植',Use:'使用物品',Work:'工程施工',Context:'对象交互',Guide:'旅人手册',Time:'时间与等待',Atelier:'作坊生产',Orders:'订单与合作'};
let game=null,view=null,db=null,generation=0,recovered=false,busy=false,settingsOpen=false,rowsKey='',lastRevision=-1,started=false,toastTimer;
let lastTime=0,lastDraw=0,lastUi=0,dirty=true,renderCount=0,frameMs=0,saveTick=-1,drawCost=0,lastSavedHash='';
const keys=new Set();let stickPointer=null,stickXY=[0,0],sentXY=[0,0];
let audio=null,audioEnabled=false,audioAt=0;const playing=new Set();
const diagnostics={ready:false,error:null,frames:0,frameMilliseconds:0,renderMilliseconds:0,state:()=>game?JSON.parse(game.state()):null,checksum:()=>game?.checksum()};
Object.defineProperty(window,'__lpw',{value:diagnostics,writable:false});
function toast(text){$('toast').textContent=String(text);$('toast').hidden=false;clearTimeout(toastTimer);toastTimer=setTimeout(()=>$('toast').hidden=true,6500);}
function safely(fn){try{return fn();}catch(e){toast(String(e));dirty=true;return undefined;}}
function setSaveStatus(s){$('save-status').textContent=s;}
function invoke(command){if(!game)return;if(!['attack','dodge'].includes(command))releaseInputs();if(settingsOpen){settingsOpen=false;$('settings').hidden=true;}safely(()=>game.command(command));if(command==='resume')started=true;dirty=true;refresh();}
function fitCanvas(){const r=$('playfield').getBoundingClientRect();const scale=Math.min(r.width/960,r.height/540);canvas.style.width=`${Math.floor(960*scale)}px`;canvas.style.height=`${Math.floor(540*scale)}px`;dirty=true;}
function refresh(){
  if(!game)return;view=JSON.parse(game.state());lastRevision=view.revision;
  $('hp').textContent=view.hp;$('stamina').textContent=view.stamina;$('coins').textContent=view.coins;
  const weather={Clear:'晴',Cloudy:'多云',Rain:'雨',Drizzle:'小雨',Thunderstorm:'雷雨',Snow:'雪',Blizzard:'暴雪',Fog:'雾',Hail:'冰雹',DustStorm:'沙尘暴'};
  $('world-clock').textContent=`第 ${view.day} 天 · ${view.time} · ${weather[view.weather]||view.weather} · ${view.speed}×`;
  $('pause').textContent=view.paused?'继续':'暂停';$('message').textContent=view.message;
  $('target').textContent=view.target||'点选人物或物品，再点交互';
  const panelVisible=view.panel!=='None'&&view.panel!=='Map'&&!settingsOpen;
  $('panel').hidden=!panelVisible;document.body.classList.toggle('in-panel',panelVisible||settingsOpen);
  $('paused-card').hidden=!view.paused||view.panel!=='None'||settingsOpen;
  $('pause-reason').textContent=view.pause_reason;
  $('panel-title').textContent=names[view.panel]||view.panel;
  $('panel-tab').hidden=!['Atelier','Market','Storage'].includes(view.panel);
  const signature=JSON.stringify([view.panel,view.entries]);
  if(signature!==rowsKey){
    rowsKey=signature;const oldScroll=$('entries').scrollTop;
    const fragment=document.createDocumentFragment();
    view.entries.forEach((row,index)=>{const b=document.createElement('button');b.type='button';b.className='entry';b.setAttribute('role','option');b.dataset.index=index;b.textContent=row.label;b.addEventListener('click',()=>{safely(()=>game.select(index));refresh();dirty=true;});fragment.append(b);});
    if(!view.entries.length){const p=document.createElement('p');p.className='muted';p.textContent='这里暂时没有可用项目。可以换一个目标或靠近相应设施。';fragment.append(p);}
    $('entries').replaceChildren(fragment);$('entries').scrollTop=oldScroll;
  }
  $('entries').querySelectorAll('.entry').forEach(b=>b.setAttribute('aria-selected',String(Number(b.dataset.index)===view.selection)));
  $('entry-detail').textContent=view.entries[view.selection]?.detail||'选择一个项目以查看实时条件。';
  $('activate').disabled=!view.entries[view.selection];
  if(view.paused)stopAudio();
}
function showSettings(){if(!game)return;releaseInputs();safely(()=>game.command('suspend'));settingsOpen=true;$('settings').hidden=false;refresh();$('menu-close').focus();}
function closeSettings(){settingsOpen=false;$('settings').hidden=true;refresh();canvas.focus({preventScroll:true});}
function releaseInputs(){keys.clear();stickXY=[0,0];sentXY=[0,0];stickPointer=null;$('stick-knob').style.transform='';if(game)safely(()=>game.movement(0,0));}
function pushMovement(){if(!game)return;const x=stickXY[0]||((keys.has('KeyD')?1:0)-(keys.has('KeyA')?1:0));const y=stickXY[1]||((keys.has('KeyS')?1:0)-(keys.has('KeyW')?1:0));if(x!==sentXY[0]||y!==sentXY[1]){safely(()=>game.movement(x,y));sentXY=[x,y];dirty=true;}}
function joystick(e){const r=$('stick').getBoundingClientRect();let x=e.clientX-r.left-r.width/2,y=e.clientY-r.top-r.height/2;const max=r.width*.32,n=Math.hypot(x,y);if(n>max){x=x/n*max;y=y/n*max;}$('stick-knob').style.transform=`translate(${x}px,${y}px)`;const dead=max*.28;stickXY=[Math.abs(x)>dead?Math.sign(x):0,Math.abs(y)>dead?Math.sign(y):0];pushMovement();}
$('stick').addEventListener('pointerdown',e=>{if(stickPointer!==null||!game)return;e.preventDefault();stickPointer=e.pointerId;$('stick').setPointerCapture(e.pointerId);joystick(e);});
$('stick').addEventListener('pointermove',e=>{if(e.pointerId===stickPointer){e.preventDefault();joystick(e);}});
for(const event of ['pointerup','pointercancel','lostpointercapture'])$('stick').addEventListener(event,e=>{if(e.pointerId===stickPointer){stickPointer=null;stickXY=[0,0];$('stick-knob').style.transform='';pushMovement();}});
window.addEventListener('pointerup',e=>{if(e.pointerId===stickPointer)releaseInputs();});
const keyboard={KeyQ:'next',KeyE:'interact',KeyI:'inventory',KeyM:'map',KeyJ:'journal',KeyC:'craft',KeyT:'market',KeyG:'gather',KeyZ:'workshop',KeyV:'work',KeyO:'council',KeyU:'use',KeyK:'garden',KeyL:'survey',KeyR:'rest',KeyY:'time',KeyP:'pause',KeyN:'step',Space:'attack',ShiftLeft:'dodge',ShiftRight:'dodge',F1:'guide',F2:'approach',F3:'orders',Equal:'faster',Minus:'slower',ArrowUp:'up',ArrowDown:'down',Enter:'activate'};
window.addEventListener('keydown',e=>{
  if(!game||e.target.closest('input,select,textarea')||e.altKey||e.metaKey)return;
  if(e.ctrlKey){if(e.code==='KeyS'){e.preventDefault();saveGame().catch(e=>toast(e.message));}return;}
  if(e.code==='Escape'){e.preventDefault();settingsOpen?closeSettings():invoke('close');return;}
  if(settingsOpen)return;
  if(['KeyW','KeyA','KeyS','KeyD'].includes(e.code)){e.preventDefault();keys.add(e.code);pushMovement();return;}
  if(e.repeat)return;
  if(e.code==='F5'){e.preventDefault();saveGame().catch(e=>toast(e.message));return;}
  if(e.code==='F9'){e.preventDefault();loadSaved().catch(e=>toast(e.message));return;}
  if(e.code==='Enter'&&e.target.closest('button'))return;
  const command=keyboard[e.code];if(command){e.preventDefault();invoke(command==='pause'?(view?.paused?'resume':'suspend'):command);}
});
window.addEventListener('keyup',e=>{if(keys.delete(e.code)){e.preventDefault();pushMovement();}});
let canvasDown=null;
canvas.addEventListener('pointerdown',e=>{if(!game)return;if(e.pointerType==='touch')document.body.classList.add('touch');canvas.focus({preventScroll:true});canvasDown={id:e.pointerId,x:e.clientX,y:e.clientY};});
canvas.addEventListener('pointerup',e=>{if(!game||!canvasDown||canvasDown.id!==e.pointerId)return;const down=canvasDown;canvasDown=null;if(Math.hypot(e.clientX-down.x,e.clientY-down.y)>14)return;const r=canvas.getBoundingClientRect();safely(()=>game.pointer((e.clientX-r.left)*960/r.width,(e.clientY-r.top)*540/r.height,e.button===2));dirty=true;refresh();});
canvas.addEventListener('pointercancel',()=>canvasDown=null);canvas.addEventListener('contextmenu',e=>e.preventDefault());
document.querySelectorAll('[data-command]').forEach(b=>b.addEventListener('click',()=>invoke(b.dataset.command)));
$('activate').addEventListener('click',()=>{if(!game||!view)return;const{selection,revision}=view;safely(()=>game.choose(selection,revision));dirty=true;refresh();});
// Honor the visible button's intent even if a safety pause arrives between paint and click.
$('pause').addEventListener('click',()=>invoke(view?.paused?'resume':'suspend'));
$('menu-open').addEventListener('click',showSettings);$('menu-close').addEventListener('click',closeSettings);
$('touch-toggle').addEventListener('click',()=>{releaseInputs();document.body.classList.toggle('touch');toast(document.body.classList.contains('touch')?'触屏摇杆已启用':'触屏摇杆已隐藏，键鼠仍可操作');});
function background(focused){releaseInputs();stopAudio();if(game)safely(()=>game.focus(focused));lastTime=performance.now();dirty=true;refresh();}
window.addEventListener('blur',()=>background(false));window.addEventListener('focus',()=>background(!document.hidden));
document.addEventListener('visibilitychange',()=>{background(!document.hidden);if(document.hidden&&started)saveGame(true).catch(e=>setSaveStatus(e.message));});
window.addEventListener('pagehide',()=>{background(false);});
new ResizeObserver(()=>{releaseInputs();fitCanvas();}).observe($('playfield'));
window.addEventListener('orientationchange',()=>{releaseInputs();if(game)safely(()=>game.command('suspend'));dirty=true;refresh();});
if(window.visualViewport)window.visualViewport.addEventListener('resize',fitCanvas);
$('fullscreen').addEventListener('click',async()=>{
  try{
    if(document.fullscreenElement){await document.exitFullscreen();return;}
    if(!$('app').requestFullscreen){toast('当前浏览器不提供此全屏接口。请横过手机，或添加到主屏幕后打开。');return;}
    await $('app').requestFullscreen();
    try{if(screen.orientation?.lock)await screen.orientation.lock('landscape');}catch{toast('已进入全屏；横屏锁定不可用时请手动旋转手机。');}
  }catch{toast('浏览器拒绝了全屏请求，游戏仍可在当前页面操作。');}
  fitCanvas();
});
document.addEventListener('fullscreenchange',()=>{$('fullscreen').textContent=document.fullscreenElement?'退出全屏':'全屏';fitCanvas();});
function openDatabase(){return new Promise((resolve,reject)=>{const req=indexedDB.open('living-pixel-world-browser-v1',1);req.onupgradeneeded=()=>{if(!req.result.objectStoreNames.contains('slots'))req.result.createObjectStore('slots',{keyPath:'id'});};req.onerror=()=>reject(req.error||new Error('无法使用浏览器存储，请导出存档。'));req.onblocked=()=>reject(new Error('存储升级被另一个页面阻塞，请关闭旧游戏页。'));req.onsuccess=()=>{req.result.onversionchange=()=>req.result.close();resolve(req.result);};});}
function readSlots(){return new Promise((resolve,reject)=>{if(!db){reject(new Error('浏览器存储不可用，请使用导出。'));return;}const tx=db.transaction('slots','readonly'),req=tx.objectStore('slots').getAll();let data=[];req.onsuccess=()=>data=req.result;tx.oncomplete=()=>resolve(data);tx.onerror=()=>reject(tx.error);tx.onabort=()=>reject(tx.error||new Error('读取事务中断'));});}
async function saveGame(automatic=false){
  if(!game||busy)return;if(!db)throw new Error('保存失败：浏览器存储不可用，仍可导出存档。');
  const savingHash=game.checksum();if(automatic&&savingHash===lastSavedHash)return;
  busy=true;$('save').disabled=true;
  try{
    const bytes=game.save(),state=JSON.parse(game.state()),now=Date.now(),expected=generation;
    if(bytes.byteLength>32*1024*1024)throw new Error('存档超过网页版 32 MiB 限制，请导出。');
    await new Promise((resolve,reject)=>{
      const tx=db.transaction('slots','readwrite'),store=tx.objectStore('slots');let failure=null;
      const get=store.get('current');get.onsuccess=()=>{
        const old=get.result,actual=old?.generation||0;
        if(actual!==expected){failure=new Error('另一个游戏页已保存更新。为保护存档，本页没有覆盖，请先导出本页世界。');tx.abort();return;}
        if(old&&!recovered)store.put({...old,id:'previous'});
        store.put({id:'current',generation:expected+1,bytes,time:now,tick:state.tick});
      };
      tx.oncomplete=()=>resolve();tx.onerror=()=>reject(tx.error||new Error('保存事务失败'));tx.onabort=()=>reject(failure||tx.error||new Error('保存事务中断'));
    });
    generation=expected+1;recovered=false;saveTick=state.tick;lastSavedHash=savingHash;
    setSaveStatus(`已保存 · 第 ${generation} 代 · ${new Date(now).toLocaleTimeString()} · tick ${state.tick}。保留上一代用于恢复。`);
    if(!automatic)toast('存档已写入当前浏览器。重要世界建议再导出一份。');
  }finally{busy=false;$('save').disabled=false;}
}
async function loadSaved(boot=false){
  if(!game)return false;if(!boot&&!confirm('载入最近存档会替换当前未保存的进度。继续？'))return false;
  const slots=await readSlots(),current=slots.find(s=>s.id==='current'),previous=slots.find(s=>s.id==='previous');generation=current?.generation||0;
  if(!current&&!previous){if(!boot)toast('当前浏览器还没有本游戏存档。');return false;}
  let lastError;
  for(const item of [current,previous].filter(Boolean)){
    try{game.load(new Uint8Array(item.bytes));recovered=item.id==='previous';saveTick=item.tick;started=true;releaseInputs();lastSavedHash=game.checksum();settingsOpen=false;$('settings').hidden=true;
      setSaveStatus(`${recovered?'当前代损坏，已恢复上一代':'已载入最近存档'} · ${new Date(item.time).toLocaleString()} · tick ${item.tick}`);
      dirty=true;refresh();if(recovered)toast('已从上一代恢复。损坏的当前代未被自动覆盖。');return true;
    }catch(e){lastError=e;}
  }
  throw new Error(`没有可校验通过的存档，当前世界未被替换：${lastError}`);
}
function download(blob,name){const url=URL.createObjectURL(blob),a=document.createElement('a');a.href=url;a.download=name;document.body.append(a);a.click();a.remove();setTimeout(()=>URL.revokeObjectURL(url),60000);}
$('save').addEventListener('click',()=>saveGame().catch(e=>{toast(e.message);setSaveStatus(e.message);}));$('save-menu').addEventListener('click',()=>saveGame().catch(e=>{toast(e.message);setSaveStatus(e.message);}));
$('load-save').addEventListener('click',()=>loadSaved().catch(e=>toast(e.message)));
$('export-save').addEventListener('click',()=>safely(()=>{const bytes=game.save();download(new Blob([bytes],{type:'application/octet-stream'}),`living-pixel-world-${Date.now()}.lpwsave`);toast('已生成存档文件，可在另一设备的同版游戏中导入。');}));
$('import-save').addEventListener('click',()=>$('save-file').click());
$('save-file').addEventListener('change',async()=>{const file=$('save-file').files[0];$('save-file').value='';if(!file||!game)return;try{if(file.size>32*1024*1024)throw new Error('文件超过 32 MiB，未读取也未替换当前世界。');if(!confirm('导入会替换当前未保存的进度。已经导出需要保留的世界了吗？'))return;const bytes=new Uint8Array(await file.arrayBuffer());game.load(bytes);releaseInputs();settingsOpen=false;$('settings').hidden=true;started=true;dirty=true;refresh();toast('文件完整校验通过，已载入。点保存才写入当前浏览器存档。');}catch(e){toast(`导入失败，当前世界保留：${e}`);}});
$('new-world').addEventListener('click',async()=>{if(!game||!confirm('创建新世界将替换屏幕上的世界。请先导出重要进度；浏览器现有存档在下次保存前不变。'))return;releaseInputs();stopAudio();$('loading-text').textContent='正在生成新世界…';$('loading').hidden=false;await new Promise(r=>setTimeout(r,30));try{const next=new BrowserGame(42,$('scenario').value);game.free();game=next;started=false;saveTick=-1;settingsOpen=false;$('settings').hidden=true;rowsKey='';dirty=true;refresh();}catch(e){toast(e);}finally{$('loading').hidden=true;lastTime=performance.now();}});
$('screenshot').addEventListener('click',()=>canvas.toBlob(blob=>{if(blob)download(blob,`living-pixel-world-${Date.now()}.png`);},'image/png'));
function stopAudio(){for(const source of playing){try{source.stop();}catch{}}playing.clear();audioAt=0;}
$('audio-toggle').addEventListener('click',async()=>{try{if(audioEnabled){audioEnabled=false;stopAudio();$('audio-toggle').textContent='开启声音';return;}const AC=window.AudioContext||window.webkitAudioContext;if(!AC)throw new Error('当前浏览器没有 Web Audio');if(!audio)audio=new AC();await audio.resume();audioEnabled=true;$('audio-toggle').textContent='关闭声音';toast('声音已开启，世界暂停或切到后台时会静音。');}catch(e){toast(`音频不可用：${e}`);}});
function pumpAudio(){if(!audioEnabled||!audio||view?.paused||document.hidden||audio.state!=='running')return;if(audioAt<audio.currentTime)audioAt=audio.currentTime;let count=0;while(audioAt<audio.currentTime+.18&&count++<3){const samples=game.audio(),buffer=audio.createBuffer(2,samples.length/2,22050);for(let c=0;c<2;c++){const data=buffer.getChannelData(c);for(let i=0;i<data.length;i++)data[i]=samples[i*2+c]*.5;}const source=audio.createBufferSource();source.buffer=buffer;source.connect(audio.destination);playing.add(source);source.onended=()=>playing.delete(source);source.start(audioAt);audioAt+=buffer.duration;}}
function animate(now){requestAnimationFrame(animate);if(!game||document.hidden)return;const delta=lastTime?now-lastTime:0;if(now-lastDraw<32&&!dirty)return;lastTime=now;lastDraw=now;const began=performance.now();
  safely(()=>game.frame(delta));
  const current=JSON.parse(game.state());
  if(dirty||!current.paused||current.revision!==lastRevision){const begin=performance.now(),pixels=game.pixels();ctx.putImageData(new ImageData(new Uint8ClampedArray(pixels.buffer,pixels.byteOffset,pixels.byteLength),960,540),0,0);drawCost=performance.now()-begin;renderCount++;}
  if(now-lastUi>180||dirty||current.panel!==view?.panel||current.paused!==view?.paused){refresh();lastUi=now;}
  dirty=false;pumpAudio();frameMs=performance.now()-began;
  Object.assign(diagnostics,{frames:renderCount,frameMilliseconds:frameMs,renderMilliseconds:drawCost});
}
setInterval(()=>{if(started&&game&&db&&!busy&&!document.hidden){saveGame(true).catch(e=>{setSaveStatus(`自动保存未完成：${e.message}`);});}},30000);
$('retry').addEventListener('click',()=>location.reload());
async function boot(){
  try{
    document.body.classList.toggle('touch',matchMedia('(pointer: coarse)').matches||navigator.maxTouchPoints>0);
    await init();$('loading-text').textContent='核心已加载，正在生成真实世界…';await new Promise(r=>setTimeout(r,20));
    game=new BrowserGame(42,'dry-fields');
    try{db=await openDatabase();await loadSaved(true);}catch(e){setSaveStatus(`存档提示：${e.message}`);toast(e.message);}
    for(const id of ['pause','save','menu-open'])$(id).disabled=false;
    $('loading').hidden=true;diagnostics.ready=true;fitCanvas();refresh();lastTime=performance.now();requestAnimationFrame(animate);
    fetch(new URL('./build.json',import.meta.url)).then(r=>r.ok?r.json():null).then(b=>{if(b){diagnostics.build=b.build_id;$('build-label').textContent=b.version;}}).catch(()=>{});
  }catch(e){diagnostics.error=String(e);$('loading-text').textContent=`加载失败：${e}。可尝试刷新，或使用支持 WebAssembly 的浏览器。`;$('retry').hidden=false;}
}
boot();

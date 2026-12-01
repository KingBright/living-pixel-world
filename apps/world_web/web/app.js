// Browser platform only: DOM, pointer/keyboard input, Canvas, IndexedDB and Web Audio.
// All world updates, rendering, menus, costs, validation and save decoding stay in Rust/WASM.
import init, { BrowserGame } from './pkg/world_web.js';

const $ = id => document.getElementById(id);
const canvas = $('world'), ctx = canvas.getContext('2d', { alpha: false });
const names = {
  Inventory: '背包与装备', Gather: '附近资源', Crafting: '制作配方', Market: '交易市场',
  Journal: '目标与日志', Storage: '储物容器', Map: '世界地图', Dialogue: '交谈',
  Council: '城镇议事', Gardening: '种植', Use: '使用物品', Work: '工程施工',
  Context: '对象交互', Guide: '旅人手册', Time: '时间与等待', Atelier: '作坊生产',
  Orders: '订单与合作',
};
const SLOT_DEFS = [
  { id: 1, currentKey: 'current', backupKey: 'previous', defaultName: '山谷存档 1' },
  { id: 2, currentKey: 'slot2-current', backupKey: 'slot2-previous', defaultName: '山谷存档 2' },
  { id: 3, currentKey: 'slot3-current', backupKey: 'slot3-previous', defaultName: '山谷存档 3' },
];
const CONTEXT_BUTTONS = {
  talk: { label: '交谈', command: 'interact', primary: true },
  trade: { label: '市场', command: 'market' },
  workshop: { label: '作坊', command: 'workshop' },
  work: { label: '工程', command: 'work' },
  gather: { label: '采集', command: 'gather' },
  craft: { label: '制作', command: 'craft' },
  garden: { label: '种植', command: 'garden' },
  storage: { label: '容器', command: 'storage' },
  use: { label: '使用', command: 'use' },
  survey: { label: '勘查', command: 'survey' },
  loot: { label: '拾取', command: 'interact', primary: true },
  gate: { label: '开关闸门', command: 'interact', primary: true },
  irrigation: { label: '启停水渠', command: 'interact', primary: true },
};
const ONBOARDING_KEY = 'lpw_onboarding_v1';
const ACTIVE_SLOT_KEY = 'lpw_active_slot_v1';
const SLOT_NAMES_KEY = 'lpw_slot_names_v1';
const AUDIO_MUTED_KEY = 'lpw_audio_muted_v1';

let wasmMemory = null;
let frameImageData = null, frameBufferRef = null, framePtr = 0, frameLen = 0, zeroCopyFrames = 0;
let game = null, view = null, db = null, busy = false;
let settingsOpen = false, wheelOpen = false;
let rowsKey = '', ctxBarKey = '', lastRevision = -1, started = false, toastTimer;
let lastTime = 0, lastDraw = 0, lastUi = 0, dirty = true, renderCount = 0, frameMs = 0, drawCost = 0;
let saveTick = -1, lastSavedHash = '';
let activeSlot = loadActiveSlot();
let recovered = false;
const slotGenerations = { 1: 0, 2: 0, 3: 0 };
const slotMeta = { 1: null, 2: null, 3: null };
const slotNames = loadSavedSlotNames();
let renamingSlot = null;

const keys = new Set();
let stickPointer = null, stickXY = [0, 0], sentXY = [0, 0];

// Audio engine state (AudioWorkletNode primary, ScriptProcessor / AudioBufferSource fallback).
let audio = null, audioWanted = readStorage(AUDIO_MUTED_KEY) !== '1', audioReady = false;
let audioInitInFlight = false, audioMode = 'idle', audioWasPlaying = false;
let workletNode = null, workletBuffered = 0;
let scriptNode = null, scriptRingL = null, scriptRingR = null, scriptW = 0, scriptR = 0, scriptFrac = 0, scriptBuffered = 0, scriptGain = 0, scriptMuted = true;
let fallbackGain = null, audioAt = 0;
const playing = new Set();

// Onboarding 3-step chain state.
let onboarding = loadOnboardingState();
let spawnOrigin = null, initialTick = null;

const diagnostics = {
  ready: false,
  error: null,
  frames: 0,
  zeroCopyFrames: 0,
  zeroCopy: false,
  audioMode: 'idle',
  activeSlot,
  frameMilliseconds: 0,
  renderMilliseconds: 0,
  state: () => (game ? JSON.parse(game.state()) : null),
  checksum: () => game?.checksum(),
};
Object.defineProperty(window, '__lpw', { value: diagnostics, writable: false });

function readStorage(key) {
  try { return localStorage.getItem(key); } catch { return null; }
}
function writeStorage(key, val) {
  try { localStorage.setItem(key, val); } catch { /* private mode */ }
}
function loadActiveSlot() {
  const n = Number(readStorage(ACTIVE_SLOT_KEY));
  return n === 1 || n === 2 || n === 3 ? n : 1;
}
function loadSavedSlotNames() {
  const defaults = { 1: SLOT_DEFS[0].defaultName, 2: SLOT_DEFS[1].defaultName, 3: SLOT_DEFS[2].defaultName };
  try {
    const parsed = JSON.parse(readStorage(SLOT_NAMES_KEY) || '{}');
    for (const def of SLOT_DEFS) {
      if (typeof parsed[def.id] === 'string' && parsed[def.id].trim()) defaults[def.id] = parsed[def.id].trim().slice(0, 24);
    }
  } catch { /* ignore */ }
  return defaults;
}
function persistSlotNames() {
  writeStorage(SLOT_NAMES_KEY, JSON.stringify(slotNames));
}
function loadOnboardingState() {
  const compact = window.innerWidth <= 720 || window.innerHeight <= 540;
  const fallback = { steps: [false, false, false], skipped: false, collapsed: compact, celebrated: false };
  try {
    const parsed = JSON.parse(readStorage(ONBOARDING_KEY) || 'null');
    if (parsed && Array.isArray(parsed.steps) && parsed.steps.length === 3) {
      return {
        steps: parsed.steps.map(Boolean),
        skipped: !!parsed.skipped,
        collapsed: typeof parsed.collapsed === 'boolean' ? parsed.collapsed : compact,
        celebrated: !!parsed.celebrated,
      };
    }
  } catch { /* ignore */ }
  return fallback;
}
function saveOnboardingState() {
  writeStorage(ONBOARDING_KEY, JSON.stringify(onboarding));
}
function slotDef(id) {
  return SLOT_DEFS.find(s => s.id === id) || SLOT_DEFS[0];
}
function setActiveSlot(id) {
  activeSlot = id === 2 || id === 3 ? id : 1;
  diagnostics.activeSlot = activeSlot;
  writeStorage(ACTIVE_SLOT_KEY, String(activeSlot));
}

function toast(text) {
  $('toast').textContent = String(text);
  $('toast').hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $('toast').hidden = true; }, 6500);
}
function safely(fn) {
  try { return fn(); } catch (e) { toast(String(e)); dirty = true; return undefined; }
}
function setSaveStatus(s) {
  $('save-status').textContent = s;
}

function closeWheel() {
  if (!wheelOpen) return;
  wheelOpen = false;
  $('quick-wheel').hidden = true;
  refresh();
}
function toggleWheel(force) {
  if (!game) return;
  const next = typeof force === 'boolean' ? force : !wheelOpen;
  if (next) {
    releaseInputs();
    if (settingsOpen) { settingsOpen = false; $('settings').hidden = true; }
    wheelOpen = true;
    $('quick-wheel').hidden = false;
  } else {
    wheelOpen = false;
    $('quick-wheel').hidden = true;
  }
  refresh();
}

function invoke(command) {
  if (!game) return;
  if (!['attack', 'dodge'].includes(command)) releaseInputs();
  if (settingsOpen) { settingsOpen = false; $('settings').hidden = true; }
  if (wheelOpen) { wheelOpen = false; $('quick-wheel').hidden = true; }
  safely(() => game.command(command));
  if (command === 'resume') started = true;
  if (command === 'interact') markOnboardingInteract();
  dirty = true;
  refresh();
}

function fitCanvas() {
  const r = $('playfield').getBoundingClientRect();
  const scale = Math.min(r.width / 960, r.height / 540);
  canvas.style.width = `${Math.floor(960 * scale)}px`;
  canvas.style.height = `${Math.floor(540 * scale)}px`;
  dirty = true;
}

function resetFrameView() {
  frameImageData = null;
  frameBufferRef = null;
  framePtr = 0;
  frameLen = 0;
}

function drawFrame() {
  const begin = performance.now();
  if (wasmMemory && typeof game.render === 'function') {
    game.render();
    const ptr = game.frame_ptr();
    const len = game.frame_len();
    const w = game.frame_width();
    const h = game.frame_height();
    const buf = wasmMemory.buffer;
    if (
      !frameImageData ||
      frameBufferRef !== buf ||
      framePtr !== ptr ||
      frameLen !== len ||
      frameImageData.data.buffer.byteLength === 0
    ) {
      const clamped = new Uint8ClampedArray(buf, ptr, len);
      frameImageData = new ImageData(clamped, w, h);
      frameBufferRef = buf;
      framePtr = ptr;
      frameLen = len;
    }
    ctx.putImageData(frameImageData, 0, 0);
    zeroCopyFrames++;
    diagnostics.zeroCopy = true;
    diagnostics.zeroCopyFrames = zeroCopyFrames;
  } else {
    const pixels = game.pixels();
    ctx.putImageData(new ImageData(new Uint8ClampedArray(pixels.buffer, pixels.byteOffset, pixels.byteLength), 960, 540), 0, 0);
  }
  drawCost = performance.now() - begin;
  renderCount++;
}

function renderContextBar() {
  const bar = $('context-bar');
  if (!view || !view.target || view.panel !== 'None' || settingsOpen || wheelOpen) {
    if (ctxBarKey !== '') { ctxBarKey = ''; bar.replaceChildren(); bar.hidden = true; }
    return;
  }
  const uses = Array.isArray(view.target_uses) ? view.target_uses : [];
  const actions = [];
  const seen = new Set();
  for (const tag of uses) {
    const spec = CONTEXT_BUTTONS[tag];
    if (spec && !seen.has(spec.command)) {
      seen.add(spec.command);
      actions.push(spec);
    }
    if (actions.length >= 3) break;
  }
  if (!seen.has('interact')) actions.unshift({ label: '交互', command: 'interact', primary: true });
  actions.push({ label: '走近', command: 'approach', primary: false });

  const sig = `${view.target}|${actions.map(a => `${a.label}:${a.command}`).join(',')}`;
  if (sig === ctxBarKey) return;
  ctxBarKey = sig;

  const frag = document.createDocumentFragment();
  for (const act of actions) {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = act.label;
    if (act.primary) b.className = 'ctx-primary';
    b.addEventListener('click', () => invoke(act.command));
    frag.append(b);
  }
  bar.replaceChildren(frag);
  bar.hidden = false;
}

const ONBOARDING_META = [
  { title: '迈出第一步', desc: '关闭手册并移动角色（WASD 或左下摇杆）', cta: '开始探索' },
  { title: '认识邻里与环境', desc: '点选场景对象或按 Q 换目标，再按 E 交互', cta: '选附近目标' },
  { title: '接手山谷事务', desc: '查看订单、工程或世界地图，开启山谷协作', cta: '打开订单' },
];

function markOnboardingInteract() {
  if (!onboarding.steps[1] && view?.target) {
    onboarding.steps[1] = true;
    saveOnboardingState();
  }
}

function updateOnboarding() {
  if (!view) return;
  if (!spawnOrigin) {
    spawnOrigin = [view.x, view.y];
    initialTick = view.tick;
  }
  let changed = false;
  if (!onboarding.steps[0] && !view.paused) {
    const moved = Math.hypot(view.x - spawnOrigin[0], view.y - spawnOrigin[1]) > 1;
    if (moved || (initialTick !== null && view.tick > initialTick + 20)) {
      onboarding.steps[0] = true;
      changed = true;
    }
  }
  if (!onboarding.steps[1] && view.target && ['Context', 'Dialogue', 'Gather', 'Market', 'Work', 'Atelier', 'Storage', 'Gardening'].includes(view.panel)) {
    onboarding.steps[1] = true;
    changed = true;
  }
  if (!onboarding.steps[2] && ['Orders', 'Work', 'Map', 'Atelier'].includes(view.panel)) {
    onboarding.steps[2] = true;
    changed = true;
  }
  const doneCount = onboarding.steps.filter(Boolean).length;
  if (doneCount === 3 && !onboarding.celebrated) {
    onboarding.celebrated = true;
    changed = true;
    toast('新手 3 步引导完成！按 Tab 或点底部「快捷」随时打开高频操作轮盘。');
  }
  if (changed) saveOnboardingState();

  const card = $('onboarding-card');
  const pill = $('onboarding-pill');
  if (onboarding.skipped) {
    card.hidden = true;
    pill.hidden = true;
    return;
  }
  $('onboarding-progress').textContent = `${doneCount}/3`;
  $('onboarding-pill-count').textContent = doneCount === 3 ? '已完成' : `${doneCount}/3`;

  if (onboarding.collapsed) {
    card.hidden = true;
    pill.hidden = false;
    return;
  }
  pill.hidden = true;
  card.hidden = false;

  const activeIdx = onboarding.steps.findIndex(done => !done);
  $('onboarding-title').textContent = activeIdx === -1 ? '新手引导已完成' : `步骤 ${activeIdx + 1}：${ONBOARDING_META[activeIdx].title}`;
  const list = $('onboarding-steps');
  const frag = document.createDocumentFragment();
  ONBOARDING_META.forEach((step, i) => {
    const li = document.createElement('li');
    if (onboarding.steps[i]) li.className = 'done';
    else if (i === activeIdx) li.className = 'active';
    const dot = document.createElement('span');
    dot.className = 'step-dot';
    dot.textContent = onboarding.steps[i] ? '✓' : String(i + 1);
    const body = document.createElement('div');
    const strong = document.createElement('strong');
    strong.textContent = step.title;
    const sub = document.createElement('div');
    sub.className = 'muted';
    sub.textContent = step.desc;
    body.append(strong, sub);
    li.append(dot, body);
    frag.append(li);
  });
  list.replaceChildren(frag);

  const cta = $('onboarding-cta');
  if (activeIdx === -1) {
    $('onboarding-hint').textContent = '已解锁全部提示，按 Tab 可随时呼出快捷轮盘。';
    cta.textContent = '收起引导';
  } else {
    $('onboarding-hint').textContent = ONBOARDING_META[activeIdx].desc;
    cta.textContent = ONBOARDING_META[activeIdx].cta;
  }
}

function runOnboardingCta() {
  if (!game) return;
  const activeIdx = onboarding.steps.findIndex(done => !done);
  if (activeIdx === -1) {
    onboarding.skipped = true;
    saveOnboardingState();
    updateOnboarding();
    return;
  }
  if (activeIdx === 0) {
    invoke('resume');
    toast('已恢复世界：用 WASD 或左下摇杆四处走走吧。');
  } else if (activeIdx === 1) {
    invoke('next');
    invoke('interact');
  } else {
    invoke('orders');
  }
}

function refresh() {
  if (!game) return;
  view = JSON.parse(game.state());
  lastRevision = view.revision;
  $('hp').textContent = view.hp;
  $('stamina').textContent = view.stamina;
  $('coins').textContent = view.coins;
  const weather = {
    Clear: '晴', Cloudy: '多云', Rain: '雨', Drizzle: '小雨', Thunderstorm: '雷雨',
    Snow: '雪', Blizzard: '暴雪', Fog: '雾', Hail: '冰雹', DustStorm: '沙尘暴',
  };
  $('world-clock').textContent = `第 ${view.day} 天 · ${view.time} · ${weather[view.weather] || view.weather} · ${view.speed}×`;
  $('pause').textContent = view.paused ? '继续' : '暂停';
  $('message').textContent = view.message;
  $('target').textContent = view.target || '点选人物或物品，再点交互';
  const panelVisible = view.panel !== 'None' && view.panel !== 'Map' && !settingsOpen;
  $('panel').hidden = !panelVisible;
  document.body.classList.toggle('in-panel', panelVisible || settingsOpen || wheelOpen);
  $('paused-card').hidden = !view.paused || view.panel !== 'None' || settingsOpen || wheelOpen;
  $('pause-reason').textContent = view.pause_reason;
  $('panel-title').textContent = names[view.panel] || view.panel;
  $('panel-tab').hidden = !['Atelier', 'Market', 'Storage'].includes(view.panel);
  const signature = JSON.stringify([view.panel, view.entries]);
  if (signature !== rowsKey) {
    rowsKey = signature;
    const oldScroll = $('entries').scrollTop;
    const fragment = document.createDocumentFragment();
    view.entries.forEach((row, index) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'entry';
      b.setAttribute('role', 'option');
      b.dataset.index = index;
      b.textContent = row.label;
      b.addEventListener('click', () => { safely(() => game.select(index)); refresh(); dirty = true; });
      fragment.append(b);
    });
    if (!view.entries.length) {
      const p = document.createElement('p');
      p.className = 'muted';
      p.textContent = '这里暂时没有可用项目。可以换一个目标或靠近相应设施。';
      fragment.append(p);
    }
    $('entries').replaceChildren(fragment);
    $('entries').scrollTop = oldScroll;
  }
  $('entries').querySelectorAll('.entry').forEach(b => b.setAttribute('aria-selected', String(Number(b.dataset.index) === view.selection)));
  $('entry-detail').textContent = view.entries[view.selection]?.detail || '选择一个项目以查看实时条件。';
  $('activate').disabled = !view.entries[view.selection];
  renderContextBar();
  updateOnboarding();
  if (view.paused) muteAudioOutput(true);
}

function showSettings() {
  if (!game) return;
  releaseInputs();
  closeWheel();
  safely(() => game.command('suspend'));
  settingsOpen = true;
  $('settings').hidden = false;
  refreshSlotsList().catch(() => {});
  refresh();
  $('menu-close').focus();
}
function closeSettings() {
  settingsOpen = false;
  renamingSlot = null;
  $('settings').hidden = true;
  refresh();
  canvas.focus({ preventScroll: true });
}
function releaseInputs() {
  keys.clear();
  stickXY = [0, 0];
  sentXY = [0, 0];
  stickPointer = null;
  $('stick-knob').style.transform = '';
  if (game) safely(() => game.movement(0, 0));
}
function pushMovement() {
  if (!game) return;
  const x = stickXY[0] || ((keys.has('KeyD') ? 1 : 0) - (keys.has('KeyA') ? 1 : 0));
  const y = stickXY[1] || ((keys.has('KeyS') ? 1 : 0) - (keys.has('KeyW') ? 1 : 0));
  if (x !== sentXY[0] || y !== sentXY[1]) {
    safely(() => game.movement(x, y));
    sentXY = [x, y];
    dirty = true;
  }
}
function joystick(e) {
  const r = $('stick').getBoundingClientRect();
  let x = e.clientX - r.left - r.width / 2, y = e.clientY - r.top - r.height / 2;
  const max = r.width * 0.32, n = Math.hypot(x, y);
  if (n > max) { x = x / n * max; y = y / n * max; }
  $('stick-knob').style.transform = `translate(${x}px,${y}px)`;
  const dead = max * 0.28;
  stickXY = [Math.abs(x) > dead ? Math.sign(x) : 0, Math.abs(y) > dead ? Math.sign(y) : 0];
  pushMovement();
}

$('stick').addEventListener('pointerdown', e => {
  if (stickPointer !== null || !game) return;
  e.preventDefault();
  stickPointer = e.pointerId;
  $('stick').setPointerCapture(e.pointerId);
  joystick(e);
});
$('stick').addEventListener('pointermove', e => {
  if (e.pointerId === stickPointer) { e.preventDefault(); joystick(e); }
});
for (const event of ['pointerup', 'pointercancel', 'lostpointercapture']) {
  $('stick').addEventListener(event, e => {
    if (e.pointerId === stickPointer) {
      stickPointer = null;
      stickXY = [0, 0];
      $('stick-knob').style.transform = '';
      pushMovement();
    }
  });
}
window.addEventListener('pointerup', e => { if (e.pointerId === stickPointer) releaseInputs(); });

const keyboard = {
  KeyQ: 'next', KeyE: 'interact', KeyI: 'inventory', KeyM: 'map', KeyJ: 'journal', KeyC: 'craft',
  KeyT: 'market', KeyG: 'gather', KeyZ: 'workshop', KeyV: 'work', KeyO: 'council', KeyU: 'use',
  KeyK: 'garden', KeyL: 'survey', KeyR: 'rest', KeyY: 'time', KeyP: 'pause', KeyN: 'step',
  Space: 'attack', ShiftLeft: 'dodge', ShiftRight: 'dodge', F1: 'guide', F2: 'approach',
  F3: 'orders', Equal: 'faster', Minus: 'slower', ArrowUp: 'up', ArrowDown: 'down', Enter: 'activate',
};
window.addEventListener('keydown', e => {
  if (!game || e.target.closest('input,select,textarea') || e.altKey || e.metaKey) return;
  if (e.ctrlKey) {
    if (e.code === 'KeyS') { e.preventDefault(); saveGame().catch(err => toast(err.message)); }
    return;
  }
  if (e.code === 'Escape') {
    e.preventDefault();
    if (wheelOpen) closeWheel();
    else if (settingsOpen) closeSettings();
    else invoke('close');
    return;
  }
  if (e.code === 'Tab' && !settingsOpen && view?.panel === 'None') {
    e.preventDefault();
    toggleWheel();
    return;
  }
  if (settingsOpen || wheelOpen) return;
  if (['KeyW', 'KeyA', 'KeyS', 'KeyD'].includes(e.code)) { e.preventDefault(); keys.add(e.code); pushMovement(); return; }
  if (e.repeat) return;
  if (e.code === 'F5') { e.preventDefault(); saveGame().catch(err => toast(err.message)); return; }
  if (e.code === 'F9') { e.preventDefault(); loadSaved().catch(err => toast(err.message)); return; }
  if (e.code === 'Enter' && e.target.closest('button')) return;
  const command = keyboard[e.code];
  if (command) {
    e.preventDefault();
    invoke(command === 'pause' ? (view?.paused ? 'resume' : 'suspend') : command);
  }
});
window.addEventListener('keyup', e => { if (keys.delete(e.code)) { e.preventDefault(); pushMovement(); } });

let canvasDown = null;
canvas.addEventListener('pointerdown', e => {
  if (!game) return;
  if (e.pointerType === 'touch') document.body.classList.add('touch');
  canvas.focus({ preventScroll: true });
  canvasDown = { id: e.pointerId, x: e.clientX, y: e.clientY };
});
canvas.addEventListener('pointerup', e => {
  if (!game || !canvasDown || canvasDown.id !== e.pointerId) return;
  const down = canvasDown;
  canvasDown = null;
  if (Math.hypot(e.clientX - down.x, e.clientY - down.y) > 14) return;
  const r = canvas.getBoundingClientRect();
  safely(() => game.pointer((e.clientX - r.left) * 960 / r.width, (e.clientY - r.top) * 540 / r.height, e.button === 2));
  dirty = true;
  refresh();
});
canvas.addEventListener('pointercancel', () => { canvasDown = null; });
canvas.addEventListener('contextmenu', e => e.preventDefault());

document.querySelectorAll('[data-command]').forEach(b => b.addEventListener('click', () => invoke(b.dataset.command)));
document.querySelectorAll('[data-wheel]').forEach(b => b.addEventListener('click', () => invoke(b.dataset.wheel)));
$('wheel-open').addEventListener('click', () => toggleWheel());
$('wheel-close').addEventListener('click', closeWheel);
$('quick-wheel').addEventListener('click', e => { if (e.target === $('quick-wheel')) closeWheel(); });

$('onboarding-collapse').addEventListener('click', () => {
  onboarding.collapsed = true;
  saveOnboardingState();
  updateOnboarding();
});
$('onboarding-pill').addEventListener('click', () => {
  onboarding.collapsed = false;
  saveOnboardingState();
  updateOnboarding();
});
$('onboarding-skip').addEventListener('click', () => {
  onboarding.skipped = true;
  saveOnboardingState();
  updateOnboarding();
  toast('已跳过新手引导，可随时在「菜单」里重看。');
});
$('onboarding-cta').addEventListener('click', runOnboardingCta);
$('onboarding-reset').addEventListener('click', () => {
  onboarding = { steps: [false, false, false], skipped: false, collapsed: false, celebrated: false };
  spawnOrigin = view ? [view.x, view.y] : null;
  initialTick = view ? view.tick : null;
  saveOnboardingState();
  closeSettings();
  updateOnboarding();
  toast('已重新开启新手 3 步引导。');
});

$('activate').addEventListener('click', () => {
  if (!game || !view) return;
  const { selection, revision } = view;
  safely(() => game.choose(selection, revision));
  dirty = true;
  refresh();
});
// Honor the visible button's intent even if a safety pause arrives between paint and click.
$('pause').addEventListener('click', () => invoke(view?.paused ? 'resume' : 'suspend'));
$('menu-open').addEventListener('click', showSettings);
$('menu-close').addEventListener('click', closeSettings);
$('touch-toggle').addEventListener('click', () => {
  releaseInputs();
  document.body.classList.toggle('touch');
  toast(document.body.classList.contains('touch') ? '触屏摇杆已启用' : '触屏摇杆已隐藏，键鼠仍可操作');
});

function background(focused) {
  releaseInputs();
  if (!focused) muteAudioOutput(true);
  if (game) safely(() => game.focus(focused));
  lastTime = performance.now();
  dirty = true;
  refresh();
}
window.addEventListener('blur', () => background(false));
window.addEventListener('focus', () => background(!document.hidden));
document.addEventListener('visibilitychange', () => {
  background(!document.hidden);
  if (document.hidden && started) saveGame(true).catch(e => setSaveStatus(e.message));
});
window.addEventListener('pagehide', () => { background(false); });
new ResizeObserver(() => { releaseInputs(); fitCanvas(); }).observe($('playfield'));
window.addEventListener('orientationchange', () => {
  releaseInputs();
  if (game) safely(() => game.command('suspend'));
  dirty = true;
  refresh();
});
if (window.visualViewport) window.visualViewport.addEventListener('resize', fitCanvas);

$('fullscreen').addEventListener('click', async () => {
  try {
    if (document.fullscreenElement) { await document.exitFullscreen(); return; }
    if (!$('app').requestFullscreen) { toast('当前浏览器不提供此全屏接口。请横过手机，或添加到主屏幕后打开。'); return; }
    await $('app').requestFullscreen();
    try { if (screen.orientation?.lock) await screen.orientation.lock('landscape'); } catch { toast('已进入全屏；横屏锁定不可用时请手动旋转手机。'); }
  } catch { toast('浏览器拒绝了全屏请求，游戏仍可在当前页面操作。'); }
  fitCanvas();
});
document.addEventListener('fullscreenchange', () => {
  $('fullscreen').textContent = document.fullscreenElement ? '退出全屏' : '全屏';
  fitCanvas();
});

// ================= IndexedDB 3-Slot Save System (Legacy Compatible) =================
function openDatabase() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open('living-pixel-world-browser-v1', 1);
    req.onupgradeneeded = () => {
      if (!req.result.objectStoreNames.contains('slots')) req.result.createObjectStore('slots', { keyPath: 'id' });
    };
    req.onerror = () => reject(req.error || new Error('无法使用浏览器存储，请导出存档。'));
    req.onblocked = () => reject(new Error('存储升级被另一个页面阻塞，请关闭旧游戏页。'));
    req.onsuccess = () => {
      req.result.onversionchange = () => req.result.close();
      resolve(req.result);
    };
  });
}
function readAllSlotRecords() {
  return new Promise((resolve, reject) => {
    if (!db) { reject(new Error('浏览器存储不可用，请使用导出。')); return; }
    const tx = db.transaction('slots', 'readonly'), req = tx.objectStore('slots').getAll();
    let data = [];
    req.onsuccess = () => { data = req.result || []; };
    tx.oncomplete = () => resolve(data);
    tx.onerror = () => reject(tx.error);
    tx.onabort = () => reject(tx.error || new Error('读取事务中断'));
  });
}

function hydrateSlotMetaFromRecords(records, syncGenerations = false) {
  for (const def of SLOT_DEFS) {
    const cur = records.find(r => r.id === def.currentKey);
    const bak = records.find(r => r.id === def.backupKey);
    const primary = cur || bak || null;
    if (primary && typeof primary.name === 'string' && primary.name.trim()) {
      slotNames[def.id] = primary.name.trim().slice(0, 24);
    }
    slotMeta[def.id] = primary ? {
      time: primary.time || 0,
      tick: primary.tick ?? 0,
      day: primary.day ?? null,
      coins: primary.coins ?? null,
      generation: cur?.generation || 0,
      hasBackup: !!bak,
      legacy: !cur?.slot && def.id === 1,
    } : null;
    if (syncGenerations) {
      slotGenerations[def.id] = cur?.generation || 0;
    }
  }
  persistSlotNames();
}

async function refreshSlotsList(syncGenerations = false) {
  if (!db) {
    renderSaveSlots();
    return;
  }
  const records = await readAllSlotRecords();
  hydrateSlotMetaFromRecords(records, syncGenerations);
  renderSaveSlots();
}

function renderSaveSlots() {
  const container = $('save-slots');
  if (!container) return;
  const frag = document.createDocumentFragment();
  for (const def of SLOT_DEFS) {
    const meta = slotMeta[def.id];
    const isActive = activeSlot === def.id;
    const card = document.createElement('div');
    card.className = `slot-card${isActive ? ' active' : ''}`;
    card.dataset.slot = String(def.id);

    const top = document.createElement('div');
    top.className = 'slot-top';
    const title = document.createElement('div');
    title.className = 'slot-title';
    const nameSpan = document.createElement('span');
    nameSpan.textContent = slotNames[def.id] || def.defaultName;
    title.append(nameSpan);
    if (isActive) {
      const badge = document.createElement('span');
      badge.className = 'slot-badge';
      badge.textContent = '当前槽';
      title.append(badge);
    }
    const metaEl = document.createElement('div');
    metaEl.className = 'slot-meta';
    if (meta) {
      const dayText = meta.day ? `第 ${meta.day} 天 · ` : '';
      const coinText = meta.coins !== null ? ` · ${meta.coins} 铜币` : '';
      const timeText = meta.time ? new Date(meta.time).toLocaleString() : '';
      metaEl.textContent = `${dayText}tick ${meta.tick}${coinText} · 第 ${meta.generation} 代 · ${timeText}`;
    } else {
      metaEl.textContent = '空槽位（尚未保存）';
    }
    top.append(title, metaEl);
    card.append(top);

    if (renamingSlot === def.id) {
      const row = document.createElement('div');
      row.className = 'slot-rename-row';
      const input = document.createElement('input');
      input.type = 'text';
      input.maxLength = 24;
      input.value = slotNames[def.id] || def.defaultName;
      input.setAttribute('aria-label', `重命名存档槽 ${def.id}`);
      const ok = document.createElement('button');
      ok.type = 'button';
      ok.className = 'primary';
      ok.textContent = '保存名称';
      const cancel = document.createElement('button');
      cancel.type = 'button';
      cancel.textContent = '取消';
      const commitRename = () => renameSlot(def.id, input.value).catch(e => toast(e.message));
      ok.addEventListener('click', commitRename);
      input.addEventListener('keydown', e => {
        if (e.key === 'Enter') { e.preventDefault(); commitRename(); }
        if (e.key === 'Escape') { e.preventDefault(); renamingSlot = null; renderSaveSlots(); }
      });
      cancel.addEventListener('click', () => { renamingSlot = null; renderSaveSlots(); });
      row.append(input, ok, cancel);
      card.append(row);
    }

    const actions = document.createElement('div');
    actions.className = 'slot-actions';

    const saveBtn = document.createElement('button');
    saveBtn.type = 'button';
    saveBtn.textContent = meta ? '覆盖保存' : '保存到此槽';
    if (isActive) saveBtn.className = 'accent-btn';
    saveBtn.addEventListener('click', async () => {
      if (meta && !isActive && !confirm(`确定用当前世界覆盖「${slotNames[def.id]}」吗？原存档会保留在上一代备份中。`)) return;
      try {
        if (!isActive) {
          // Switching target slot explicitly adopts its latest generation before saving.
          const recs = await readAllSlotRecords();
          const cur = recs.find(r => r.id === def.currentKey);
          slotGenerations[def.id] = cur?.generation || 0;
        }
        await saveGame(false, def.id);
      } catch (e) {
        toast(e.message);
        setSaveStatus(e.message);
      }
    });

    const loadBtn = document.createElement('button');
    loadBtn.type = 'button';
    loadBtn.textContent = '载入';
    loadBtn.disabled = !meta;
    loadBtn.addEventListener('click', () => loadSaved(false, def.id).catch(e => toast(e.message)));

    const renameBtn = document.createElement('button');
    renameBtn.type = 'button';
    renameBtn.textContent = '重命名';
    renameBtn.addEventListener('click', () => {
      renamingSlot = renamingSlot === def.id ? null : def.id;
      renderSaveSlots();
      const inp = container.querySelector(`.slot-card[data-slot="${def.id}"] input`);
      if (inp) { inp.focus(); inp.select(); }
    });

    const delBtn = document.createElement('button');
    delBtn.type = 'button';
    delBtn.className = 'danger';
    delBtn.textContent = '删除';
    delBtn.disabled = !meta;
    delBtn.addEventListener('click', () => deleteSlot(def.id).catch(e => toast(e.message)));

    actions.append(saveBtn, loadBtn, renameBtn, delBtn);
    card.append(actions);
    frag.append(card);
  }
  container.replaceChildren(frag);
}

async function renameSlot(slotId, rawName) {
  const def = slotDef(slotId);
  const cleaned = String(rawName || '').trim().slice(0, 24) || def.defaultName;
  slotNames[def.id] = cleaned;
  persistSlotNames();
  renamingSlot = null;
  if (db) {
    await new Promise((resolve, reject) => {
      const tx = db.transaction('slots', 'readwrite'), store = tx.objectStore('slots');
      const get = store.get(def.currentKey);
      get.onsuccess = () => {
        if (get.result) store.put({ ...get.result, name: cleaned, slot: def.id });
      };
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error || new Error('重命名失败'));
    });
  }
  renderSaveSlots();
  toast(`已将 ${def.id} 号槽命名为「${cleaned}」`);
}

async function deleteSlot(slotId) {
  const def = slotDef(slotId);
  if (!confirm(`确定删除「${slotNames[def.id]}」及其恢复备份吗？此操作无法撤销。`)) return;
  if (!db) throw new Error('浏览器存储不可用');
  await new Promise((resolve, reject) => {
    const tx = db.transaction('slots', 'readwrite'), store = tx.objectStore('slots');
    store.delete(def.currentKey);
    store.delete(def.backupKey);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error || new Error('删除存档槽失败'));
  });
  slotGenerations[def.id] = 0;
  slotMeta[def.id] = null;
  if (activeSlot === def.id) {
    lastSavedHash = '';
    recovered = false;
    setSaveStatus(`已删除「${slotNames[def.id]}」，当前画面中的世界仍保留在内存。`);
  }
  renderSaveSlots();
  toast(`已清空「${slotNames[def.id]}」`);
}

async function saveGame(automatic = false, targetSlot = activeSlot) {
  if (!game || busy) return;
  if (!db) throw new Error('保存失败：浏览器存储不可用，仍可导出存档。');
  const def = slotDef(targetSlot);
  const savingHash = game.checksum();
  if (automatic && targetSlot === activeSlot && savingHash === lastSavedHash) return;
  busy = true;
  $('save').disabled = true;
  try {
    const bytes = game.save(), state = JSON.parse(game.state()), now = Date.now();
    const expected = slotGenerations[def.id] || 0;
    if (bytes.byteLength > 32 * 1024 * 1024) throw new Error('存档超过网页版 32 MiB 限制，请导出。');
    await new Promise((resolve, reject) => {
      const tx = db.transaction('slots', 'readwrite'), store = tx.objectStore('slots');
      let failure = null;
      const get = store.get(def.currentKey);
      get.onsuccess = () => {
        const old = get.result, actual = old?.generation || 0;
        if (actual !== expected) {
          failure = new Error('另一个游戏页已保存更新。为保护存档，本页没有覆盖，请先导出本页世界。');
          tx.abort();
          return;
        }
        if (old && !recovered) store.put({ ...old, id: def.backupKey, slot: def.id });
        store.put({
          id: def.currentKey,
          slot: def.id,
          name: slotNames[def.id] || def.defaultName,
          generation: expected + 1,
          bytes,
          time: now,
          tick: state.tick,
          day: state.day,
          coins: state.coins,
        });
      };
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error || new Error('保存事务失败'));
      tx.onabort = () => reject(failure || tx.error || new Error('保存事务中断'));
    });
    slotGenerations[def.id] = expected + 1;
    setActiveSlot(def.id);
    recovered = false;
    saveTick = state.tick;
    lastSavedHash = savingHash;
    slotMeta[def.id] = {
      time: now,
      tick: state.tick,
      day: state.day,
      coins: state.coins,
      generation: slotGenerations[def.id],
      hasBackup: expected > 0,
      legacy: false,
    };
    renderSaveSlots();
    setSaveStatus(`已保存 · 「${slotNames[def.id]}」第 ${slotGenerations[def.id]} 代 · ${new Date(now).toLocaleTimeString()} · tick ${state.tick}。保留上一代用于恢复。`);
    if (!automatic) toast(`已写入「${slotNames[def.id]}」。重要世界建议再导出一份。`);
  } finally {
    busy = false;
    $('save').disabled = false;
  }
}

async function loadSaved(boot = false, targetSlot = activeSlot) {
  if (!game) return false;
  const def = slotDef(targetSlot);
  if (!boot && !confirm(`载入「${slotNames[def.id]}」会替换当前未保存的进度。继续？`)) return false;
  const records = await readAllSlotRecords();
  hydrateSlotMetaFromRecords(records, boot);
  const current = records.find(s => s.id === def.currentKey);
  const previous = records.find(s => s.id === def.backupKey);
  slotGenerations[def.id] = current?.generation || 0;
  if (!current && !previous) {
    renderSaveSlots();
    if (!boot) toast(`「${slotNames[def.id]}」目前为空。`);
    return false;
  }
  let lastError;
  for (const item of [current, previous].filter(Boolean)) {
    try {
      game.load(new Uint8Array(item.bytes));
      setActiveSlot(def.id);
      recovered = item.id === def.backupKey;
      saveTick = item.tick;
      started = true;
      releaseInputs();
      lastSavedHash = game.checksum();
      settingsOpen = false;
      $('settings').hidden = true;
      renderSaveSlots();
      setSaveStatus(`${recovered ? '当前代损坏，已恢复上一代' : `已载入「${slotNames[def.id]}」`} · ${new Date(item.time).toLocaleString()} · tick ${item.tick}`);
      dirty = true;
      refresh();
      if (recovered) toast('已从上一代恢复。损坏的当前代未被自动覆盖。');
      return true;
    } catch (e) {
      lastError = e;
    }
  }
  throw new Error(`没有可校验通过的存档，当前世界未被替换：${lastError}`);
}

function download(blob, name) {
  const url = URL.createObjectURL(blob), a = document.createElement('a');
  a.href = url;
  a.download = name;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}

$('save').addEventListener('click', () => saveGame().catch(e => { toast(e.message); setSaveStatus(e.message); }));
$('save-menu').addEventListener('click', () => saveGame().catch(e => { toast(e.message); setSaveStatus(e.message); }));
$('load-save').addEventListener('click', () => loadSaved().catch(e => toast(e.message)));
$('export-save').addEventListener('click', () => safely(() => {
  const bytes = game.save();
  download(new Blob([bytes], { type: 'application/octet-stream' }), `living-pixel-world-slot${activeSlot}-${Date.now()}.lpwsave`);
  toast('已生成存档文件，可在另一设备的同版游戏中导入。');
}));
$('import-save').addEventListener('click', () => $('save-file').click());
$('save-file').addEventListener('change', async () => {
  const file = $('save-file').files[0];
  $('save-file').value = '';
  if (!file || !game) return;
  try {
    if (file.size > 32 * 1024 * 1024) throw new Error('文件超过 32 MiB，未读取也未替换当前世界。');
    if (!confirm('导入会替换当前未保存的进度。已经导出需要保留的世界了吗？')) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    game.load(bytes);
    releaseInputs();
    settingsOpen = false;
    $('settings').hidden = true;
    started = true;
    dirty = true;
    refresh();
    toast(`文件完整校验通过，已载入。点保存才会写入「${slotNames[activeSlot]}」。`);
  } catch (e) {
    toast(`导入失败，当前世界保留：${e}`);
  }
});
$('new-world').addEventListener('click', async () => {
  if (!game || !confirm(`创建新世界将替换屏幕上的世界。浏览器各存档槽在下次保存前不变（当前指向「${slotNames[activeSlot]}」）。`)) return;
  releaseInputs();
  muteAudioOutput(true);
  $('loading-text').textContent = '正在生成新世界…';
  $('loading').hidden = false;
  await new Promise(r => setTimeout(r, 30));
  try {
    const next = new BrowserGame(42, $('scenario').value);
    game.free();
    game = next;
    resetFrameView();
    started = false;
    saveTick = -1;
    lastSavedHash = '';
    settingsOpen = false;
    $('settings').hidden = true;
    rowsKey = '';
    ctxBarKey = '';
    spawnOrigin = null;
    initialTick = null;
    dirty = true;
    refresh();
  } catch (e) {
    toast(e);
  } finally {
    $('loading').hidden = true;
    lastTime = performance.now();
  }
});
$('screenshot').addEventListener('click', () => canvas.toBlob(blob => {
  if (blob) download(blob, `living-pixel-world-${Date.now()}.png`);
}, 'image/png'));

// ================= Web Audio: AudioWorkletNode + Graceful Fallback =================
function updateAudioUi() {
  const topBtn = $('audio-top');
  const menuBtn = $('audio-toggle');
  if (topBtn) {
    topBtn.textContent = audioWanted ? '🔊' : '🔇';
    topBtn.setAttribute('aria-pressed', String(audioWanted));
    topBtn.title = audioWanted ? '点击静音环境声景' : '点击开启环境声景';
  }
  if (menuBtn) {
    menuBtn.textContent = audioWanted ? '关闭声音' : '开启声音';
  }
}

function muteAudioOutput(flush = false) {
  audioWasPlaying = false;
  if (audioMode === 'worklet' && workletNode) {
    try {
      workletNode.port.postMessage({ type: 'mute', muted: true });
      if (flush) {
        workletNode.port.postMessage({ type: 'flush' });
        workletBuffered = 0;
      }
    } catch { /* ignore */ }
  } else if (audioMode === 'script') {
    scriptMuted = true;
    if (flush) { scriptW = 0; scriptR = 0; scriptFrac = 0; scriptBuffered = 0; }
  } else if (audioMode === 'buffer') {
    for (const source of playing) { try { source.stop(); } catch {} }
    playing.clear();
    audioAt = 0;
  }
}

function setupScriptFallback(srcRate) {
  if (typeof audio.createScriptProcessor !== 'function') return false;
  const CAP = 24576;
  scriptRingL = new Float32Array(CAP);
  scriptRingR = new Float32Array(CAP);
  scriptW = 0; scriptR = 0; scriptFrac = 0; scriptBuffered = 0; scriptGain = 0; scriptMuted = true;
  scriptNode = audio.createScriptProcessor(2048, 0, 2);
  scriptNode.onaudioprocess = ev => {
    const outL = ev.outputBuffer.getChannelData(0);
    const outR = ev.outputBuffer.getChannelData(1);
    const step = srcRate / audio.sampleRate;
    const targetGain = scriptMuted ? 0 : 0.42;
    for (let i = 0; i < outL.length; i++) {
      scriptGain += (targetGain - scriptGain) * 0.01;
      if (scriptBuffered >= 2) {
        const i0 = scriptR, i1 = i0 + 1 === CAP ? 0 : i0 + 1, t = scriptFrac;
        outL[i] = (scriptRingL[i0] + (scriptRingL[i1] - scriptRingL[i0]) * t) * scriptGain;
        outR[i] = (scriptRingR[i0] + (scriptRingR[i1] - scriptRingR[i0]) * t) * scriptGain;
        scriptFrac += step;
        if (scriptFrac >= 1) {
          const adv = Math.floor(scriptFrac);
          scriptFrac -= adv;
          const consume = Math.min(adv, scriptBuffered - 1);
          scriptR = (scriptR + consume) % CAP;
          scriptBuffered -= consume;
        }
      } else {
        outL[i] = 0;
        outR[i] = 0;
      }
    }
  };
  scriptNode.connect(audio.destination);
  audioMode = 'script';
  return true;
}

async function ensureAudioInitialized(interactive = false) {
  if (audioReady) {
    if (audio && audio.state === 'suspended') {
      try { await audio.resume(); } catch { /* ignore */ }
    }
    return true;
  }
  if (audioInitInFlight) return false;
  const AC = window.AudioContext || window.webkitAudioContext;
  if (!AC) {
    audioMode = 'unavailable';
    diagnostics.audioMode = audioMode;
    if (interactive) toast('当前浏览器不支持 Web Audio');
    return false;
  }
  audioInitInFlight = true;
  try {
    if (!audio) audio = new AC();
    if (audio.state === 'suspended') await audio.resume();
    const srcRate = (game && typeof game.audio_sample_rate === 'function') ? game.audio_sample_rate() : 22050;
    if (window.isSecureContext && audio.audioWorklet && typeof AudioWorkletNode !== 'undefined') {
      try {
        await audio.audioWorklet.addModule(new URL('./audio-worklet.js', import.meta.url));
        workletNode = new AudioWorkletNode(audio, 'lpw-audio-processor', {
          numberOfOutputs: 1,
          outputChannelCount: [2],
          processorOptions: { srcRate },
        });
        workletNode.port.onmessage = ev => {
          if (ev.data?.type === 'level') workletBuffered = ev.data.buffered;
        };
        workletNode.connect(audio.destination);
        audioMode = 'worklet';
      } catch {
        if (!setupScriptFallback(srcRate)) {
          fallbackGain = audio.createGain();
          fallbackGain.gain.value = 0.42;
          fallbackGain.connect(audio.destination);
          audioMode = 'buffer';
        }
      }
    } else if (!setupScriptFallback(srcRate)) {
      fallbackGain = audio.createGain();
      fallbackGain.gain.value = 0.42;
      fallbackGain.connect(audio.destination);
      audioMode = 'buffer';
    }
    audioReady = true;
    diagnostics.audioMode = audioMode;
    return true;
  } catch (e) {
    if (interactive) toast(`音频不可用：${e.message || e}`);
    return false;
  } finally {
    audioInitInFlight = false;
  }
}

async function toggleAudio() {
  audioWanted = !audioWanted;
  writeStorage(AUDIO_MUTED_KEY, audioWanted ? '0' : '1');
  updateAudioUi();
  if (!audioWanted) {
    muteAudioOutput(true);
    toast('环境声景已静音。');
    return;
  }
  const ok = await ensureAudioInitialized(true);
  if (ok) {
    pumpAudio();
    toast(audioMode === 'worklet' ? '环境声景已开启（AudioWorklet 低抖动模式）。' : '环境声景已开启（兼容模式）。');
  }
}

$('audio-top').addEventListener('click', () => { toggleAudio(); });
$('audio-toggle').addEventListener('click', () => { toggleAudio(); });

// Auto-unlock gentle ambient audio on the very first user gesture without throwing autoplay warnings.
function onFirstUserGesture() {
  if (!audioWanted || audioReady || !game) return;
  ensureAudioInitialized(false).then(ok => {
    if (ok) {
      window.removeEventListener('pointerdown', onFirstUserGesture, true);
      window.removeEventListener('keydown', onFirstUserGesture, true);
      pumpAudio();
    }
  });
}
window.addEventListener('pointerdown', onFirstUserGesture, { capture: true, passive: true });
window.addEventListener('keydown', onFirstUserGesture, { capture: true, passive: true });

function pumpAudio() {
  if (!game || !audioReady || !audio) return;
  const shouldPlay = audioWanted && !view?.paused && !document.hidden && audio.state === 'running';
  if (!shouldPlay) {
    if (audioWasPlaying) muteAudioOutput(false);
    return;
  }
  const srcRate = typeof game.audio_sample_rate === 'function' ? game.audio_sample_rate() : 22050;
  if (audioMode === 'worklet' && workletNode) {
    if (!audioWasPlaying) {
      workletNode.port.postMessage({ type: 'mute', muted: false });
      audioWasPlaying = true;
    }
    let pushes = 0;
    while (workletBuffered < 7200 && pushes++ < 3) {
      const pcm = game.audio();
      workletBuffered += pcm.length >> 1;
      workletNode.port.postMessage({ type: 'samples', pcm, rate: srcRate }, [pcm.buffer]);
    }
  } else if (audioMode === 'script' && scriptRingL) {
    scriptMuted = false;
    audioWasPlaying = true;
    const CAP = scriptRingL.length;
    let pushes = 0;
    while (scriptBuffered < 7200 && pushes++ < 3) {
      const pcm = game.audio();
      const frames = pcm.length >> 1;
      const free = CAP - 1 - scriptBuffered;
      if (frames > free) {
        const drop = Math.min(scriptBuffered, frames - free);
        scriptR = (scriptR + drop) % CAP;
        scriptBuffered -= drop;
      }
      for (let i = 0; i < frames; i++) {
        scriptRingL[scriptW] = pcm[i * 2];
        scriptRingR[scriptW] = pcm[i * 2 + 1];
        scriptW++;
        if (scriptW === CAP) scriptW = 0;
      }
      scriptBuffered += frames;
    }
  } else if (audioMode === 'buffer') {
    audioWasPlaying = true;
    if (audioAt < audio.currentTime) audioAt = audio.currentTime;
    let count = 0;
    while (audioAt < audio.currentTime + 0.22 && count++ < 3) {
      const samples = game.audio();
      const buffer = audio.createBuffer(2, samples.length / 2, srcRate);
      for (let c = 0; c < 2; c++) {
        const data = buffer.getChannelData(c);
        for (let i = 0; i < data.length; i++) data[i] = samples[i * 2 + c];
      }
      const source = audio.createBufferSource();
      source.buffer = buffer;
      source.connect(fallbackGain || audio.destination);
      playing.add(source);
      source.onended = () => playing.delete(source);
      source.start(audioAt);
      audioAt += buffer.duration;
    }
  }
}

function animate(now) {
  requestAnimationFrame(animate);
  if (!game || document.hidden) return;
  const delta = lastTime ? now - lastTime : 0;
  if (now - lastDraw < 32 && !dirty) return;
  lastTime = now;
  lastDraw = now;
  const began = performance.now();
  safely(() => game.frame(delta));
  const current = JSON.parse(game.state());
  if (dirty || !current.paused || current.revision !== lastRevision) {
    drawFrame();
  }
  if (now - lastUi > 180 || dirty || current.panel !== view?.panel || current.paused !== view?.paused) {
    refresh();
    lastUi = now;
  }
  dirty = false;
  pumpAudio();
  frameMs = performance.now() - began;
  Object.assign(diagnostics, {
    frames: renderCount,
    zeroCopyFrames,
    frameMilliseconds: frameMs,
    renderMilliseconds: drawCost,
    audioMode,
  });
}

setInterval(() => { pumpAudio(); }, 80);
setInterval(() => {
  if (started && game && db && !busy && !document.hidden) {
    saveGame(true).catch(e => { setSaveStatus(`自动保存未完成：${e.message}`); });
  }
}, 30000);

$('retry').addEventListener('click', () => location.reload());

async function boot() {
  try {
    const params = new URLSearchParams(location.search);
    if (params.get('embedded') === '1') {
      const lobbyLink = $('lobby-link');
      if (lobbyLink) lobbyLink.hidden = true;
    }
    updateAudioUi();
    document.body.classList.toggle('touch', matchMedia('(pointer: coarse)').matches || navigator.maxTouchPoints > 0);
    const wasmExports = await init();
    wasmMemory = wasmExports?.memory || null;
    $('loading-text').textContent = '核心已加载，正在生成真实世界…';
    await new Promise(r => setTimeout(r, 20));
    game = new BrowserGame(42, 'dry-fields');
    try {
      db = await openDatabase();
      await loadSaved(true, activeSlot);
    } catch (e) {
      setSaveStatus(`存档提示：${e.message}`);
      toast(e.message);
    }
    renderSaveSlots();
    for (const id of ['pause', 'save', 'menu-open']) $(id).disabled = false;
    $('loading').hidden = true;
    diagnostics.ready = true;
    fitCanvas();
    refresh();
    lastTime = performance.now();
    requestAnimationFrame(animate);
    fetch(new URL('./build.json', import.meta.url))
      .then(r => (r.ok ? r.json() : null))
      .then(b => {
        if (b) {
          diagnostics.build = b.build_id;
          $('build-label').textContent = b.version;
        }
      })
      .catch(() => {});
  } catch (e) {
    diagnostics.error = String(e);
    $('loading-text').textContent = `加载失败：${e}。可尝试刷新，或使用支持 WebAssembly 的浏览器。`;
    $('retry').hidden = false;
  }
}

boot();

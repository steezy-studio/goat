// Drive odkaz – logika okna
const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const listen = (ev, cb) => window.__TAURI__.event.listen(ev, cb);

const $ = (s) => document.querySelector(s);
const card = $('#card');
const input = $('#link');
const openBtn = $('#open');
const preview = $('#preview');
const crumbsEl = $('#crumbs');
const messageEl = $('#message');

let platform = 'windows';
let current = null;     // poslední výsledek resolve
let seq = 0;            // proti závodům při psaní
let timer = null;
let settings = null;
let recording = null;   // právě nahrávaný .recorder

const IDLE_TEXT = 'Vlož odkaz a uvidíš, kde je soubor na disku.';

// ---------------------------------------------------------------- velikost okna

function fit() {
  requestAnimationFrame(() => {
    const r = card.getBoundingClientRect();
    const m = parseFloat(getComputedStyle(card).marginTop) || 0;
    invoke('fit_window', { width: r.width + 2 * m, height: r.height + 2 * m }).catch(() => {});
  });
}
new ResizeObserver(fit).observe(card);

// ---------------------------------------------------------------- náhled cesty

function setState(state) { preview.dataset.state = state; }

function renderCrumbs(list) {
  crumbsEl.textContent = '';
  list.forEach((name, i) => {
    if (i > 0) {
      const sep = document.createElement('span');
      sep.className = 'sep';
      sep.textContent = '›';
      crumbsEl.appendChild(sep);
    }
    const c = document.createElement('span');
    c.className = 'crumb' + (i === 0 ? ' root' : '') + (i === list.length - 1 ? ' last' : '');
    c.textContent = name;
    c.title = name;
    crumbsEl.appendChild(c);
  });
}

function render(res, extraMessage) {
  current = res;
  const st = res ? res.status : 'empty';
  openBtn.disabled = !(res && (st === 'found' || st === 'partial'));
  $('#open-label').textContent = res && res.isFolder && st === 'found' ? 'Otevřít složku' : 'Otevřít umístění';

  if (!res || st === 'empty') {
    setState('idle');
    renderCrumbs([]);
    messageEl.textContent = extraMessage || IDLE_TEXT;
    if (extraMessage) setState('error');
    return;
  }
  renderCrumbs(res.crumbs || []);
  if (st === 'found') {
    setState('ok');
    messageEl.textContent = extraMessage || '';
  } else if (st === 'partial') {
    setState('warn');
    messageEl.textContent = extraMessage || res.message;
  } else {
    setState('error');
    messageEl.textContent = extraMessage || res.message;
  }
}

async function resolveNow(extraMessage) {
  const link = input.value.trim();
  const my = ++seq;
  if (!link) { render(null, extraMessage); return; }
  setState('loading');
  try {
    const res = await invoke('resolve_link', { link });
    if (my === seq) render(res, extraMessage);
  } catch (e) {
    if (my === seq) render(null, String(e));
  }
}

input.addEventListener('input', () => {
  clearTimeout(timer);
  timer = setTimeout(() => resolveNow(), 180);
});

async function openNow() {
  const link = input.value.trim();
  if (!link) return;
  clearTimeout(timer);
  setState('loading');
  try {
    const res = await invoke('open_link', { link });
    render(res);
  } catch (e) {
    render(null, String(e));
  }
}

openBtn.addEventListener('click', openNow);

// ---------------------------------------------------------------- pohledy

function showView(name) {
  $('#view-main').classList.toggle('hidden', name !== 'main');
  $('#view-settings').classList.toggle('hidden', name !== 'settings');
  if (name === 'main') {
    input.focus();
  } else {
    loadSettings();
  }
  fit();
}

$('#gear').addEventListener('click', () => showView('settings'));
$('#back').addEventListener('click', () => showView('main'));

document.addEventListener('keydown', (e) => {
  if (recording) return; // klávesy si bere nahrávání zkratky
  const settingsOpen = !$('#view-settings').classList.contains('hidden');
  if (e.key === 'Escape') {
    e.preventDefault();
    if (settingsOpen) showView('main');
    else invoke('hide');
  } else if (e.key === 'Enter' && !settingsOpen) {
    e.preventDefault();
    openNow();
  } else if (e.key === ',' && (e.metaKey || e.ctrlKey)) {
    e.preventDefault();
    showView(settingsOpen ? 'main' : 'settings');
  }
});

listen('show', (ev) => {
  const p = ev.payload || {};
  stopRecording(true);
  if (p.link) {
    input.value = p.link;
  }
  showView(p.view === 'settings' ? 'settings' : 'main');
  if (p.view !== 'settings') {
    input.focus();
    input.select();
    input.scrollLeft = 0;
    resolveNow(p.message || undefined);
  }
});

// ---------------------------------------------------------------- nastavení

const KEY_NAMES = {
  Space: { mac: 'Mezerník', win: 'Mezerník' },
  Enter: { mac: '↩', win: 'Enter' },
  Tab: { mac: '⇥', win: 'Tab' },
  ArrowUp: { mac: '↑', win: '↑' }, ArrowDown: { mac: '↓', win: '↓' },
  ArrowLeft: { mac: '←', win: '←' }, ArrowRight: { mac: '→', win: '→' },
  Backquote: { mac: '`', win: '`' }, Minus: { mac: '-', win: '-' }, Equal: { mac: '=', win: '=' },
  BracketLeft: { mac: '[', win: '[' }, BracketRight: { mac: ']', win: ']' },
  Semicolon: { mac: ';', win: ';' }, Quote: { mac: "'", win: "'" }, Backslash: { mac: '\\', win: '\\' },
  Comma: { mac: ',', win: ',' }, Period: { mac: '.', win: '.' }, Slash: { mac: '/', win: '/' },
};
const MOD_NAMES = {
  Control: { mac: '⌃', win: 'Ctrl' },
  Alt: { mac: '⌥', win: 'Alt' },
  Shift: { mac: '⇧', win: 'Shift' },
  Super: { mac: '⌘', win: 'Win' },
  CommandOrControl: { mac: '⌘', win: 'Ctrl' },
};

function keyLabel(part) {
  const k = platform === 'mac' ? 'mac' : 'win';
  if (MOD_NAMES[part]) return MOD_NAMES[part][k];
  if (KEY_NAMES[part]) return KEY_NAMES[part][k];
  if (/^Key[A-Z]$/.test(part)) return part.slice(3);
  if (/^Digit\d$/.test(part)) return part.slice(5);
  if (/^Numpad\d$/.test(part)) return 'Num ' + part.slice(6);
  return part;
}

function paintRecorder(el, accel, live) {
  el.textContent = '';
  if (live !== undefined) {
    if (live.length === 0) {
      const ph = document.createElement('span');
      ph.className = 'placeholder';
      ph.textContent = 'Stiskni zkratku…';
      el.appendChild(ph);
    }
    live.forEach((p) => { const k = document.createElement('kbd'); k.textContent = keyLabel(p); el.appendChild(k); });
    return;
  }
  if (!accel) {
    const ph = document.createElement('span');
    ph.className = 'placeholder';
    ph.textContent = 'Nastavit zkratku';
    el.appendChild(ph);
    return;
  }
  accel.split('+').forEach((p) => {
    const k = document.createElement('kbd');
    k.textContent = keyLabel(p);
    el.appendChild(k);
  });
  const x = document.createElement('span');
  x.className = 'clear';
  x.textContent = '×';
  x.title = 'Vypnout zkratku';
  x.addEventListener('click', (e) => {
    e.stopPropagation();
    saveSetting(el.dataset.key, '');
  });
  el.appendChild(x);
}

function paintSettings() {
  if (!settings) return;
  document.querySelectorAll('.recorder').forEach((el) => paintRecorder(el, settings[el.dataset.key]));
  $('#autostart').checked = !!settings.autostart;
  $('#prefill').checked = !!settings.prefill;
}

async function loadSettings() {
  settings = await invoke('get_settings');
  paintSettings();
}

async function saveSetting(key, value) {
  const next = { ...settings, [key]: value };
  const res = await invoke('save_settings', { settings: next });
  settings = res.settings;
  $('#errors').textContent = (res.errors || []).join(' ');
  paintSettings();
  fit();
}

$('#autostart').addEventListener('change', (e) => saveSetting('autostart', e.target.checked));
$('#prefill').addEventListener('change', (e) => saveSetting('prefill', e.target.checked));

function startRecording(el) {
  if (recording === el) return;
  stopRecording(true);
  recording = el;
  el.classList.add('recording');
  paintRecorder(el, null, []);
  invoke('suspend_shortcuts');
}

function stopRecording(cancelled) {
  if (!recording) return;
  const el = recording;
  recording = null;
  el.classList.remove('recording');
  paintRecorder(el, settings ? settings[el.dataset.key] : '');
  if (cancelled) invoke('resume_shortcuts');
}

document.querySelectorAll('.recorder').forEach((el) => {
  el.addEventListener('click', () => startRecording(el));
  el.addEventListener('keydown', (e) => {
    if (!recording && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); startRecording(el); }
  });
});

function modsOf(e) {
  const m = [];
  if (e.ctrlKey) m.push('Control');
  if (e.altKey) m.push('Alt');
  if (e.shiftKey) m.push('Shift');
  if (e.metaKey) m.push('Super');
  return m;
}

window.addEventListener('keydown', (e) => {
  if (!recording) return;
  e.preventDefault();
  e.stopPropagation();
  const mods = modsOf(e);
  if (e.key === 'Escape' && mods.length === 0) { stopRecording(true); return; }
  if ((e.key === 'Backspace' || e.key === 'Delete') && mods.length === 0) {
    const key = recording.dataset.key;
    stopRecording(false);
    saveSetting(key, '');
    return;
  }
  if (/^(Shift|Control|Alt|Meta|OS)(Left|Right)?$/.test(e.code) || ['Shift', 'Control', 'Alt', 'Meta'].includes(e.key)) {
    paintRecorder(recording, null, mods);
    return;
  }
  const isFn = /^F\d{1,2}$/.test(e.code);
  const strong = mods.some((m) => m !== 'Shift');
  if (!strong && !isFn) {
    $('#errors').textContent = 'Zkratka musí obsahovat ⌃, ⌥ nebo ⌘ (na Windows Ctrl, Alt nebo Win).';
    paintRecorder(recording, null, []);
    return;
  }
  const accel = [...mods, e.code].join('+');
  const key = recording.dataset.key;
  stopRecording(false);
  saveSetting(key, accel);
}, true);

window.addEventListener('keyup', (e) => {
  if (recording) paintRecorder(recording, null, modsOf(e));
}, true);

window.addEventListener('blur', () => stopRecording(true));

// ---------------------------------------------------------------- start

(async () => {
  try { platform = await invoke('platform_name'); } catch (e) {}
  document.documentElement.dataset.platform = platform;
  try { settings = await invoke('get_settings'); } catch (e) {}
  render(null);
  fit();
})();

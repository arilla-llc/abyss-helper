// Звук: пресет «Abyss Rock» — музыкальные фрагменты из бандла (`public/sounds/rock-*.ogg`, same-origin fetch →
// decodeAudioData, кэш AudioBuffer); остальные пресеты — синтез Web Audio, он же запасной, если файл не загрузился.
// Голос — speechSynthesis (в WebView2 — системные голоса Windows), свои звуки — байты из Rust (`read_sound`).
// Синтез идёт через общую цепочку: компрессор → лимитер → общая громкость, чтобы громкие пресеты не клиппили;
// файлы уже нормализованы по громкости — им только лимитер и общая громкость.
//
// Автовоспроизведение: Tauri (wry) запускает WebView2 с `--autoplay-policy=no-user-gesture-required`, поэтому
// AudioContext в приложении стартует сразу. В обычном Chromium (демо в браузере) контекст до первого жеста
// пользователя — `suspended`: «разблокируем» его первым кликом/клавишей по окну (`armUnlock`).

/** Уровень важности: info — спокойно, warn — внимание, danger — длиннее и громче. */
export type Tone = 'info' | 'warn' | 'danger';
export type SynthId = 'soft' | 'alarm' | 'siren' | 'klaxon' | 'radar';
export type PresetId = 'rock' | SynthId;
/** Пресет по умолчанию (с 0.2.2) — музыкальные фрагменты; синтез — варианты и запасной. */
export const DEFAULT_PRESET: PresetId = 'rock';
/** Запасной синтез, если фрагмент пресета-файла не загрузился. */
export const FALLBACK_SYNTH: SynthId = 'soft';
export const SYNTH_PRESETS: SynthId[] = ['soft', 'alarm', 'siren', 'klaxon', 'radar'];
export const PRESETS: PresetId[] = ['rock', ...SYNTH_PRESETS];
export const isPreset = (v: unknown): v is PresetId => typeof v === 'string' && (PRESETS as string[]).includes(v);
export const isSynth = (v: unknown): v is SynthId => typeof v === 'string' && (SYNTH_PRESETS as string[]).includes(v);

/** Пресеты-файлы: уровень → имя файла в `public/sounds` (без .ogg). Длина фрагмента любая — берётся из буфера. */
export const FILE_PRESETS: Partial<Record<PresetId, Record<Tone, string>>> = {
  rock: { info: 'rock-info', warn: 'rock-warning', danger: 'rock-danger' },
};
export const presetFile = (p: PresetId, lv: Tone): string | null => FILE_PRESETS[p]?.[lv] ?? null;

export type AudioState = 'running' | 'suspended' | 'unsupported';
export type SoundStatus = { audio: AudioState; voice: 'yes' | 'no' | 'unsupported'; voiceName: string | null };

/** Громкость уровня (после компрессора, иначе он сгладит разницу): danger — громче всех. */
const LEVEL_GAIN: Record<Tone, number> = { info: 0.55, warn: 0.75, danger: 1 };
export const levelGain = (lv: Tone) => LEVEL_GAIN[lv] ?? 1;

// ── синтез ──
type Ctx = BaseAudioContext;
type Built = { length: number };

function env(g: GainNode, s: number, d: number, peak: number, attack = 0.008, release = 0.03) {
  g.gain.setValueAtTime(0.0001, s);
  g.gain.exponentialRampToValueAtTime(peak, s + attack);
  g.gain.setValueAtTime(peak, Math.max(s + attack, s + d - release));
  g.gain.exponentialRampToValueAtTime(0.0001, s + d);
}

function osc(c: Ctx, type: OscillatorType, freq: number, s: number, d: number, out: AudioNode, peak: number, attack?: number, release?: number) {
  const o = c.createOscillator();
  const g = c.createGain();
  o.type = type;
  o.frequency.setValueAtTime(freq, s);
  env(g, s, d, peak, attack, release);
  o.connect(g).connect(out);
  o.start(s);
  o.stop(s + d + 0.05);
  return o;
}

function lowpass(c: Ctx, out: AudioNode, f: number, q = 0.7) {
  const lp = c.createBiquadFilter();
  lp.type = 'lowpass';
  lp.frequency.value = f;
  lp.Q.value = q;
  lp.connect(out);
  return lp;
}

/** «Мягкий» (как в 0.2.0): два тона вверх / три ровных / «ти-та» дважды. */
function soft(c: Ctx, out: AudioNode, t0: number, lv: Tone): Built {
  const N: Record<Tone, { type: OscillatorType; notes: [number, number, number][] }> = {
    info: { type: 'sine', notes: [[784, 0, 0.42], [1047, 0.14, 0.55]] },
    warn: { type: 'triangle', notes: [[880, 0, 0.22], [880, 0.2, 0.22], [1175, 0.4, 0.45]] },
    danger: { type: 'triangle', notes: [[988, 0, 0.17], [740, 0.17, 0.2], [988, 0.42, 0.17], [740, 0.59, 0.3]] },
  };
  const lp = lowpass(c, out, 3200);
  const spec = N[lv];
  for (const [f, at, d] of spec.notes) osc(c, spec.type, f, t0 + at, d, lp, 0.2, 0.015, d * 0.8);
  return { length: Math.max(...spec.notes.map(([, at, d]) => at + d)) };
}

/** «Тревога»: громкий двухтоновый сигнал (высокий-низкий), квадрат через фильтр; 3 повтора (info 2, danger 5). */
function alarm(c: Ctx, out: AudioNode, t0: number, lv: Tone): Built {
  const reps = lv === 'info' ? 2 : lv === 'warn' ? 3 : 5;
  const step = lv === 'danger' ? 0.26 : 0.3;
  const lp = lowpass(c, out, 2600, 1.2);
  let t = t0;
  for (let i = 0; i < reps; i++) {
    for (const f of [932, 698]) {
      osc(c, 'square', f, t, step - 0.02, lp, 0.22, 0.005, 0.02);
      osc(c, 'sine', f * 2, t, step - 0.02, lp, 0.08, 0.005, 0.02);
      t += step;
    }
  }
  return { length: t - t0 };
}

/** «Сирена»: нарастающий свип пилообразной волной (info 1 свип, warn 2, danger 3 и длиннее). */
function siren(c: Ctx, out: AudioNode, t0: number, lv: Tone): Built {
  const sweeps = lv === 'info' ? 1 : lv === 'warn' ? 2 : 3;
  const d = lv === 'danger' ? 1.0 : 0.85;
  const lp = lowpass(c, out, 2800, 0.9);
  let t = t0;
  for (let i = 0; i < sweeps; i++) {
    for (const det of [0, 6]) {
      const o = c.createOscillator();
      const g = c.createGain();
      o.type = 'sawtooth';
      o.detune.value = det;
      o.frequency.setValueAtTime(420, t);
      o.frequency.exponentialRampToValueAtTime(1250, t + d * 0.92);
      env(g, t, d, 0.16, 0.06, 0.08);
      o.connect(g).connect(lp);
      o.start(t);
      o.stop(t + d + 0.05);
    }
    t += d + 0.06;
  }
  return { length: t - t0 };
}

function shaper(c: Ctx, amount: number) {
  const ws = c.createWaveShaper();
  const n = 1024;
  const curve = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    const x = (i / (n - 1)) * 2 - 1;
    curve[i] = Math.tanh(amount * x) / Math.tanh(amount);
  }
  ws.curve = curve;
  ws.oversample = '2x';
  return ws;
}

/** «Клаксон»: резкий гудок двумя расстроенными пилами с лёгким дисторшеном (info 2 гудка, warn/danger 3; danger длиннее). */
function klaxon(c: Ctx, out: AudioNode, t0: number, lv: Tone): Built {
  const honks = lv === 'info' ? 2 : 3;
  const d = lv === 'danger' ? 0.5 : 0.34;
  const gap = 0.12;
  const bp = c.createBiquadFilter();
  bp.type = 'peaking';
  bp.frequency.value = 1400;
  bp.Q.value = 1.4;
  bp.gain.value = 6;
  const lp = lowpass(c, out, 3500);
  const ws = shaper(c, 3);
  const pre = c.createGain();
  pre.gain.value = 0.9;
  pre.connect(ws).connect(bp).connect(lp);
  let t = t0;
  for (let i = 0; i < honks; i++) {
    for (const f of [370, 466]) osc(c, 'sawtooth', f, t, d, pre, 0.55, 0.004, 0.03);
    t += d + gap;
  }
  return { length: t - t0 - gap };
}

/** «Радар»: быстрые писки (info 4, warn 6, danger 10 и выше тоном). */
function radar(c: Ctx, out: AudioNode, t0: number, lv: Tone): Built {
  const n = lv === 'info' ? 4 : lv === 'warn' ? 6 : 10;
  const f = lv === 'danger' ? 1760 : 1480;
  const on = 0.06, off = 0.055;
  const lp = lowpass(c, out, 5000);
  let t = t0;
  for (let i = 0; i < n; i++) {
    osc(c, 'square', f, t, on, lp, 0.16, 0.003, 0.015);
    osc(c, 'sine', f, t, on, lp, 0.18, 0.003, 0.015);
    t += on + off;
  }
  return { length: t - t0 - off };
}

const SYNTH: Record<SynthId, (c: Ctx, out: AudioNode, t0: number, lv: Tone) => Built> = { soft, alarm, siren, klaxon, radar };

/**
 * Цепочка: вход → компрессор → лимитер → громкость → выход. Возвращает вход.
 * Компрессор выравнивает пресеты по громкости, лимитер (почти «кирпичная стена» на −1 dBFS) не даёт клиппить.
 */
export function masterChain(c: Ctx, volume: number, dest: AudioNode = c.destination): AudioNode {
  const input = c.createGain();
  const comp = c.createDynamicsCompressor();
  comp.threshold.value = -18;
  comp.knee.value = 8;
  comp.ratio.value = 4;
  comp.attack.value = 0.004;
  comp.release.value = 0.2;
  const makeup = c.createGain();
  makeup.gain.value = 1.6;
  const lim = c.createDynamicsCompressor();
  lim.threshold.value = -3;
  lim.knee.value = 0;
  lim.ratio.value = 20;
  lim.attack.value = 0.001;
  lim.release.value = 0.08;
  const vol = c.createGain();
  vol.gain.value = Math.max(0, Math.min(1, volume)) * 0.85;
  input.connect(comp).connect(makeup).connect(lim).connect(vol).connect(dest);
  track(c, vol);
  return input;
}

/** Цепочка для готовых (нормализованных) файлов: вход → лимитер → громкость → выход, без компрессора-подъёма. */
export function fileChain(c: Ctx, volume: number, dest: AudioNode = c.destination): AudioNode {
  const input = c.createGain();
  const lim = c.createDynamicsCompressor();
  lim.threshold.value = -1;
  lim.knee.value = 0;
  lim.ratio.value = 20;
  lim.attack.value = 0.001;
  lim.release.value = 0.08;
  const vol = c.createGain();
  vol.gain.value = Math.max(0, Math.min(1, volume));
  input.connect(lim).connect(vol).connect(dest);
  track(c, vol);
  return input;
}

/** Выходы звучащих цепочек — чтобы «заглушить» оборвал и длинный фрагмент, и синтез. */
const outputs = new Set<GainNode>();
function track(c: Ctx, out: GainNode) {
  if (c !== ctx) return; // OfflineAudioContext — только подсчёт длины
  outputs.add(out);
  // через минуту цепочка точно отзвучала — не держим ссылку
  setTimeout(() => outputs.delete(out), 60_000);
}

/** Нарисовать пресет в контекст (живой или OfflineAudioContext). Громкость уровня — в `masterChain`
 *  (`volume * levelGain(level)`). Возвращает длительность, с. */
export function renderPreset(c: Ctx, out: AudioNode, preset: PresetId, level: Tone, t0: number): number {
  return SYNTH[isSynth(preset) ? preset : FALLBACK_SYNTH](c, out, t0, level).length;
}

/** Длительность пресета (с) — чтобы голос начинался после сигнала. */
const lengthCache = new Map<string, number>();
export function presetLength(preset: PresetId, level: Tone): number {
  const k = `${preset}:${level}`;
  let v = lengthCache.get(k);
  if (v == null) {
    v = 1;
    try {
      // OfflineAudioContext только для подсчёта длительности: ничего не рендерим
      const OC = typeof OfflineAudioContext !== 'undefined' ? OfflineAudioContext : undefined;
      if (OC) { const c = new OC(1, 4410, 44100); v = renderPreset(c, c.destination, preset, level, 0); }
    } catch { /* нет Web Audio */ }
    lengthCache.set(k, v);
  }
  return v;
}

// ── контекст ──
type AC = typeof AudioContext;
const AudioCtor: AC | undefined = typeof window !== 'undefined'
  ? (window.AudioContext ?? (window as unknown as { webkitAudioContext?: AC }).webkitAudioContext)
  : undefined;

let ctx: AudioContext | null = null;
const listeners = new Set<() => void>();
const notify = () => listeners.forEach((f) => f());

function context(): AudioContext | null {
  if (!AudioCtor) return null;
  if (!ctx) {
    try {
      ctx = new AudioCtor();
      ctx.addEventListener('statechange', notify);
    } catch {
      return null;
    }
  }
  return ctx;
}

export function audioState(): AudioState {
  const c = context();
  if (!c) return 'unsupported';
  return c.state === 'running' ? 'running' : 'suspended';
}

/** Попробовать запустить контекст (без жеста может не выйти — тогда останется suspended). */
export async function unlock(): Promise<AudioState> {
  const c = context();
  if (!c) return 'unsupported';
  if (c.state !== 'running') await c.resume().catch(() => {});
  notify();
  return audioState();
}

/** Разблокировать звук первым кликом/клавишей по окну. Возвращает функцию отписки. */
export function armUnlock(): () => void {
  const on = () => { unlock().then((s) => { if (s === 'running') off(); }); };
  const off = () => {
    window.removeEventListener('pointerdown', on, true);
    window.removeEventListener('keydown', on, true);
  };
  window.addEventListener('pointerdown', on, true);
  window.addEventListener('keydown', on, true);
  unlock().catch(() => {});
  return off;
}

export function onSoundChange(f: () => void): () => void {
  listeners.add(f);
  const synth = typeof speechSynthesis !== 'undefined' ? speechSynthesis : null;
  synth?.addEventListener?.('voiceschanged', f);
  return () => { listeners.delete(f); synth?.removeEventListener?.('voiceschanged', f); };
}

/** Сыграть пресет. volume 0..1. Возвращает false, если звук недоступен или контекст ещё заблокирован. */
export function playPreset(preset: PresetId, level: Tone, volume: number): boolean {
  const c = context();
  if (!c) return false;
  if (c.state !== 'running') { c.resume().catch(() => {}); return false; }
  renderPreset(c, masterChain(c, volume * levelGain(level)), preset, level, c.currentTime + 0.02);
  return true;
}

/** Оборвать всё, что звучит (кнопка заглушки в оверлее / выключатель в настройках). */
let stopGen = 0;
export function stopAudio() {
  stopGen++;
  const c = ctx;
  for (const out of outputs) {
    try {
      if (c) { out.gain.cancelScheduledValues(c.currentTime); out.gain.setTargetAtTime(0, c.currentTime, 0.03); }
      setTimeout(() => { try { out.disconnect(); } catch { /* уже */ } }, 150);
    } catch { /* уже отключено */ }
  }
  outputs.clear();
  currentFile = null;
}

// ── файлы пресетов (бандл) ──
/** Адрес фрагмента: same-origin (`/sounds/…` у страницы приложения). */
export const presetFileUrl = (name: string) => `/sounds/${name}.ogg`;

async function fetchBytes(url: string): Promise<ArrayBuffer> {
  const r = await fetch(url, { credentials: 'same-origin', cache: 'force-cache' });
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  return r.arrayBuffer();
}

/** Загрузить и декодировать фрагменты заранее (первое уведомление — без задержки). Ошибки — молча: будет синтез. */
export function preloadPreset(p: PresetId) {
  const c = context();
  const files = FILE_PRESETS[p];
  if (!c || !files) return;
  for (const name of Object.values(files)) decode(c, `file:${name}`, () => fetchBytes(presetFileUrl(name))).catch(() => {});
}

/** Играющий фрагмент: длительность и приглушение (ducking) под голос. */
export type FilePlay = { duration: number; duck: (level?: number) => void; unduck: () => void };

/** Звучащий фрагмент: новый фрагмент плавно обрывает предыдущий (песни не накладываются). */
let currentFile: { out: GainNode; src: AudioBufferSourceNode } | null = null;

/**
 * Сыграть фрагмент пресета-файла уровня `lv`. Возвращает null, если файла нет / не загрузился / не декодировался
 * (тогда — синтез того же уровня) или контекст ещё заблокирован (тогда `locked`).
 */
export async function playPresetFile(p: PresetId, lv: Tone, volume: number): Promise<FilePlay | 'locked' | 'stopped' | null> {
  const name = presetFile(p, lv);
  const c = context();
  if (!name || !c) return null;
  if (c.state !== 'running') { c.resume().catch(() => {}); return 'locked'; }
  const gen = stopGen;
  let buf: AudioBuffer;
  try {
    buf = await decode(c, `file:${name}`, () => fetchBytes(presetFileUrl(name)));
  } catch {
    return null;
  }
  if (gen !== stopGen) return 'stopped'; // заглушили, пока грузился
  if (currentFile) {
    const prev = currentFile;
    const t = c.currentTime;
    prev.out.gain.cancelScheduledValues(t);
    prev.out.gain.setValueAtTime(prev.out.gain.value, t);
    prev.out.gain.linearRampToValueAtTime(0, t + 0.15);
    try { prev.src.stop(t + 0.2); } catch { /* уже */ }
  }
  const out = c.createGain(); // для обрыва следующим фрагментом
  out.connect(fileChain(c, volume));
  const duck = c.createGain();
  duck.connect(out);
  const src = c.createBufferSource();
  src.buffer = buf;
  src.connect(duck);
  src.start(c.currentTime + 0.02);
  const me = { out, src };
  currentFile = me;
  src.onended = () => { if (currentFile === me) currentFile = null; };
  const ramp = (to: number, s: number) => {
    const t = c.currentTime;
    duck.gain.cancelScheduledValues(t);
    duck.gain.setValueAtTime(duck.gain.value, t);
    duck.gain.linearRampToValueAtTime(to, t + s);
  };
  return { duration: buf.duration, duck: (level = 0.35) => ramp(level, 0.25), unduck: () => ramp(1, 0.4) };
}

// ── свои звуки ──
const decoded = new Map<string, Promise<AudioBuffer>>();

/** Декодировать с кэшем (ошибка — не кэшируется: следующая попытка загрузит заново). */
function decode(c: BaseAudioContext, id: string, load: () => Promise<ArrayBuffer>): Promise<AudioBuffer> {
  let p = decoded.get(id);
  if (!p) {
    p = load().then((b) => c.decodeAudioData(b.slice(0)));
    decoded.set(id, p);
    p.catch(() => decoded.delete(id));
  }
  return p;
}

/** Сыграть свой звук (байты — из `read_sound`). Возвращает длительность (с) или null, если не вышло. */
export async function playBuffer(id: string, load: () => Promise<ArrayBuffer>, volume: number): Promise<number | null> {
  const c = context();
  if (!c) return null;
  // без жеста resume() в браузере не завершится — не ждём его, как и у сигналов
  if (c.state !== 'running') { c.resume().catch(() => {}); return null; }
  try {
    const buf = await decode(c, id, load);
    const src = c.createBufferSource();
    src.buffer = buf;
    src.connect(masterChain(c, volume));
    src.start(c.currentTime + 0.02);
    return buf.duration;
  } catch {
    return null;
  }
}

export const forgetBuffer = (id: string) => decoded.delete(id);

// ── голос ──
export type VoiceOpts = { name?: string | null; rate?: number; pitch?: number };
export type VoiceInfo = { name: string; lang: string; local: boolean; isDefault: boolean };

const base = (lang: string) => lang.toLowerCase().replace('_', '-').split('-')[0];

/** Все голоса системы (в WebView2 — установленные голоса Windows). */
export function listVoices(): VoiceInfo[] {
  if (typeof speechSynthesis === 'undefined') return [];
  return speechSynthesis.getVoices().map((v) => ({ name: v.name, lang: v.lang, local: v.localService, isDefault: v.default }));
}

export const voiceMatchesLang = (v: Pick<VoiceInfo, 'lang'>, lang: string) => base(v.lang) === lang;

/** Голос: выбранный по имени (если есть в системе), иначе лучший для языка интерфейса (локальный предпочтительнее). */
export function voiceFor(lang: string, name?: string | null): SpeechSynthesisVoice | null {
  if (typeof speechSynthesis === 'undefined') return null;
  const voices = speechSynthesis.getVoices();
  if (name) { const v = voices.find((x) => x.name === name); if (v) return v; }
  const all = voices.filter((v) => base(v.lang) === lang);
  return all.find((v) => v.localService && v.default) ?? all.find((v) => v.localService) ?? all[0] ?? null;
}

/** Сказать фразу. Нет голоса — false (тогда остаётся только сигнал). onEnd — фраза закончилась (или оборвана). */
export function speak(text: string, lang: string, volume: number, o: VoiceOpts = {}, onEnd?: () => void): boolean {
  const v = voiceFor(lang, o.name);
  if (!v) return false;
  const u = new SpeechSynthesisUtterance(text);
  u.voice = v;
  u.lang = v.lang;
  u.volume = Math.max(0, Math.min(1, volume));
  u.rate = Math.max(0.5, Math.min(2, o.rate ?? 1));
  u.pitch = Math.max(0, Math.min(2, o.pitch ?? 1));
  if (onEnd) { u.onend = onEnd; u.onerror = onEnd; }
  speechSynthesis.speak(u);
  return true;
}

/** Оборвать голос. */
export function stopVoice() {
  if (typeof speechSynthesis !== 'undefined') speechSynthesis.cancel?.();
}

export function soundStatus(lang: string, voiceName?: string | null): SoundStatus {
  const v = typeof speechSynthesis === 'undefined' ? undefined : voiceFor(lang, voiceName);
  return { audio: audioState(), voice: v === undefined ? 'unsupported' : v ? 'yes' : 'no', voiceName: v?.name ?? null };
}

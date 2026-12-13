import { test, expect, openMain, openOverlay } from './fixtures';
import type { Page } from '@playwright/test';

// Звуковые уведомления: логика порогов на мок-данных. Что сыграно, видно в window.__abyssSounds
// (сигнал Web Audio и голос — в безголовом Chromium голосов обычно нет, тогда только сигнал).
type Played = {
  kind: string; tone: string; text: string; preset: string | null; custom: string | null; source: string | null; fallback?: boolean;
  voice: boolean; voiceName: string | null; audio: boolean;
};
const played = (page: Page) => page.evaluate(() => (window as unknown as { __abyssSounds?: Played[] }).__abyssSounds ?? []);

/** Настройки мока до загрузки страницы (как сохранённый settings.json). */
async function seed(page: Page, sounds: object) {
  await page.addInitScript((s) => {
    if (!localStorage.getItem('mock-settings')) localStorage.setItem('mock-settings', JSON.stringify({ sounds: s }));
  }, sounds);
}

const ALERTS = (minutes: number[], extra: object[] = []) => ({
  enabled: true, volume: 0.6, voice: true,
  alerts: [...minutes.map((m) => ({ kind: 'time_left', enabled: true, minutes: m })), ...extra],
});

test.describe('звук', () => {
  test('порог «осталось 9 минут» — один раз; повтор после перезагрузки не звучит', async ({ page }) => {
    // мок: в абиссе 10:55, до закрытия 9:05 → порог 9 мин через ~5 с
    await seed(page, ALERTS([10, 9, 5], [{ kind: 'forecast_danger', enabled: true }]));
    await openOverlay(page, 'lang=ru');
    await expect.poll(() => played(page), { timeout: 10_000 }).toHaveLength(1);
    const [p] = await played(page);
    expect(p).toMatchObject({ kind: 'time_left', tone: 'info', text: 'осталось 9 минут' });
    await page.waitForTimeout(2500);
    expect(await played(page)).toHaveLength(1); // не повторяется каждую секунду; 10 мин уже прошли — не звучит
    await page.reload();
    await expect(page.locator('.ov-run')).toBeVisible();
    await page.waitForTimeout(2000);
    expect(await played(page)).toHaveLength(0);
  });

  test('«не успеваешь» — один раз за комнату; английская фраза', async ({ page }) => {
    await openOverlay(page, 'mock=danger&lang=en');
    await expect.poll(() => played(page)).toHaveLength(1);
    expect((await played(page))[0]).toMatchObject({ kind: 'forecast_danger', tone: 'danger', text: 'you won’t make it in time' });
    await page.waitForTimeout(2000);
    expect(await played(page)).toHaveLength(1);
  });

  test('мультибокс: голос называет персонажа', async ({ page }) => {
    await seed(page, ALERTS([9]));
    await openOverlay(page, 'mock=multi&lang=en');
    await expect.poll(() => played(page), { timeout: 10_000 }).toHaveLength(1);
    expect((await played(page))[0].text).toBe('Main Pilot: 9 minutes left');
  });

  test('группа своих окон — одно событие на группу', async ({ page }) => {
    await seed(page, ALERTS([9]));
    await openOverlay(page, 'mock=group&lang=en');
    await expect.poll(() => played(page), { timeout: 10_000 }).toHaveLength(1);
    expect((await played(page))[0].text).toBe('9 minutes left'); // в абиссе одна карточка — без имени
    await page.waitForTimeout(2000);
    expect(await played(page)).toHaveLength(1);
  });

  test('после выхода: «скопируй трюм» и «может не хватить» (?mock=after / idle)', async ({ page }) => {
    await seed(page, ALERTS([], [{ kind: 'run_end_copy', enabled: true }, { kind: 'supply_low', enabled: true }]));
    await openOverlay(page, 'mock=after&lang=ru');
    await expect.poll(async () => (await played(page)).map((x) => x.kind)).toContain('run_end_copy');
    expect((await played(page)).find((x) => x.kind === 'run_end_copy')!.text).toBe('Main Pilot: скопируй трюм');
  });

  test('кнопка звука в оверлее глушит уведомления и сохраняется', async ({ page }) => {
    await seed(page, ALERTS([9]));
    await openOverlay(page, 'lang=en');
    const btn = page.getByTestId('ov-sound');
    await expect(btn).toBeEnabled();
    await expect(btn).toHaveAttribute('title', /on — mute/);
    await btn.click();
    await expect(btn).toHaveClass(/off/);
    await page.waitForTimeout(7000); // порог 9 мин прошёл бы
    expect(await played(page)).toHaveLength(0);
    // в «Настройках» — тот же общий выключатель
    await openMain(page, 'settings', 'lang=en');
    await expect(page.getByTestId('snd-enabled')).not.toBeChecked();
  });

  test('«Настройки → Звук»: пороги, «Проверить», статус разблокировки', async ({ page }) => {
    await openMain(page, 'settings');
    const card = page.getByTestId('sound-card');
    await expect(card.locator('[data-testid="snd-time_left"]')).toHaveCount(4); // 10, 5, 2, 1
    await expect(card.locator('[data-testid="snd-time_left"]').first()).toContainText('Осталось 10 минут');
    // свой порог, сортировка по убыванию; удалить
    await card.getByTestId('snd-add-input').fill('3');
    await card.getByTestId('snd-add').click();
    await expect(card.locator('[data-testid="snd-time_left"]')).toHaveCount(5);
    await expect(card.locator('[data-testid="snd-time_left"]').nth(2)).toHaveAttribute('data-minutes', '3');
    await card.locator('[data-testid="snd-time_left"][data-minutes="2"]').getByTestId('snd-remove').click();
    await expect(card.locator('[data-testid="snd-time_left"]')).toHaveCount(4);
    // выключенные по умолчанию события
    await expect(card.getByTestId('snd-room_over_avg').locator('input[type=checkbox]')).not.toBeChecked();
    await expect(card.getByTestId('snd-forecast_danger').locator('input[type=checkbox]')).toBeChecked();
    // «Проверить» — клик заодно разблокирует звук (жест пользователя)
    await card.getByTestId('snd-forecast_danger').getByTestId('snd-test').click();
    await expect.poll(() => played(page)).toHaveLength(1);
    expect((await played(page))[0]).toMatchObject({ kind: 'forecast_danger', text: 'не успеваешь до закрытия' });
    await expect(card.getByTestId('snd-status')).toHaveText('Звук разблокирован');
    // сохраняется
    await page.reload();
    await expect(page.getByTestId('sound-card').locator('[data-testid="snd-time_left"][data-minutes="3"]')).toHaveCount(1);
  });

  test('пресеты: общий выбор, уровни важности и свой звук для уведомления', async ({ page }) => {
    await openMain(page, 'settings', 'lang=en');
    const card = page.getByTestId('sound-card');
    const seg = card.getByTestId('snd-preset');
    await expect(seg.locator('[data-preset]')).toHaveText(['Abyss Rock', 'Soft', 'Alarm', 'Siren', 'Klaxon', 'Radar']);
    await expect(seg.locator('[data-preset="rock"]')).toHaveAttribute('aria-checked', 'true');
    await seg.locator('[data-preset="alarm"]').click();
    await expect(seg.locator('[data-preset="alarm"]')).toHaveAttribute('aria-checked', 'true');
    // уровни: info — 10 мин, warn — 5 мин, danger — 1 мин
    await card.getByTestId('snd-level-danger').click();
    await card.getByTestId('snd-level-info').click();
    await expect.poll(() => played(page)).toHaveLength(2);
    let log = await played(page);
    expect(log[0]).toMatchObject({ preset: 'alarm', source: 'synth:alarm', tone: 'danger', text: '1 minute left', audio: true });
    expect(log[1]).toMatchObject({ preset: 'alarm', tone: 'info', text: '10 minutes left' });
    // свой пресет у «не успеваешь»; остальные — общий
    const fd = card.getByTestId('snd-forecast_danger');
    await expect(fd.getByTestId('snd-sound')).toHaveValue('');
    await expect(fd.getByTestId('snd-sound').locator('option').first()).toHaveText('Default (Alarm)');
    await fd.getByTestId('snd-sound').selectOption('siren');
    await fd.getByTestId('snd-test').click();
    await card.locator('[data-testid="snd-time_left"][data-minutes="5"]').getByTestId('snd-test').click();
    await expect.poll(() => played(page)).toHaveLength(4);
    log = await played(page);
    expect(log[2]).toMatchObject({ kind: 'forecast_danger', preset: 'siren', tone: 'danger' });
    expect(log[3]).toMatchObject({ kind: 'time_left', preset: 'alarm', tone: 'warn' });
    // сохраняется
    await page.reload();
    await expect(page.getByTestId('snd-preset').locator('[data-preset="alarm"]')).toHaveAttribute('aria-checked', 'true');
    await expect(page.getByTestId('snd-forecast_danger').getByTestId('snd-sound')).toHaveValue('siren');
    const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings')!).sounds);
    expect(saved.preset).toBe('alarm');
    expect(saved.alerts.find((a: { kind: string }) => a.kind === 'forecast_danger').sound).toBe('siren');
  });

  test('оверлей играет общий пресет и свой пресет уведомления', async ({ page }) => {
    await seed(page, { ...ALERTS([9]), preset: 'klaxon', alerts: [{ kind: 'time_left', enabled: true, minutes: 9, sound: 'radar' }] });
    await openOverlay(page, 'lang=en');
    await expect.poll(() => played(page), { timeout: 10_000 }).toHaveLength(1);
    expect((await played(page))[0]).toMatchObject({ kind: 'time_left', preset: 'radar', tone: 'info' });
  });

  test('голос: в безголовом браузере голосов нет — «только сигнал» и подсказка', async ({ page }) => {
    await openMain(page, 'settings', 'lang=en');
    const card = page.getByTestId('sound-card');
    const sel = card.getByTestId('snd-voice');
    await expect(sel).toHaveValue('off');
    await expect(sel.locator('option')).toHaveText(['Signal only (no voice)']);
    await expect(card.getByTestId('snd-voice-none')).toHaveText('No voices found on this system — signal only.');
    await expect(card.getByTestId('snd-voice-test')).toBeDisabled();
    await expect(card.getByTestId('snd-voice-all')).toBeDisabled();
    await card.getByTestId('snd-voice-help').locator('summary').click();
    await expect(card.getByTestId('snd-voice-help')).toContainText('Add voices');
    await expect(card.getByTestId('snd-voice-help')).toContainText('Microsoft Irina');
    // «Проверить» — только сигнал
    await card.getByTestId('snd-level-warn').click();
    await expect.poll(() => played(page)).toHaveLength(1);
    expect((await played(page))[0]).toMatchObject({ voice: false, audio: true });
  });

  test('голос: список голосов, фильтр по языку, скорость, «Проверить голос» (заглушка speechSynthesis)', async ({ page }) => {
    await page.addInitScript(() => {
      const voices = [
        { name: 'Microsoft Irina - Russian (Russia)', lang: 'ru-RU', localService: true, default: false, voiceURI: 'irina' },
        { name: 'Microsoft Pavel - Russian (Russia)', lang: 'ru-RU', localService: true, default: false, voiceURI: 'pavel' },
        { name: 'Microsoft David - English (United States)', lang: 'en-US', localService: true, default: true, voiceURI: 'david' },
      ];
      const spoken: unknown[] = [];
      (window as unknown as { __spoken: unknown[] }).__spoken = spoken;
      class U { text: string; voice: unknown = null; lang = ''; volume = 1; rate = 1; pitch = 1; constructor(t: string) { this.text = t; } }
      (window as unknown as { SpeechSynthesisUtterance: unknown }).SpeechSynthesisUtterance = U;
      Object.defineProperty(speechSynthesis, 'getVoices', { value: () => voices });
      Object.defineProperty(speechSynthesis, 'speak', { value: (u: U) => spoken.push({ text: u.text, voice: (u.voice as { name: string }).name, rate: u.rate, pitch: u.pitch }) });
    });
    await openMain(page, 'settings', 'lang=ru');
    const card = page.getByTestId('sound-card');
    const sel = card.getByTestId('snd-voice');
    await expect(sel).toHaveValue('auto');
    await expect(sel.locator('option')).toHaveText([
      'Только сигнал (без голоса)', 'Авто — Microsoft Irina - Russian (Russia)',
      'Microsoft Irina - Russian (Russia) (ru-RU)', 'Microsoft Pavel - Russian (Russia) (ru-RU)',
    ]);
    await card.getByTestId('snd-voice-all').check();
    await expect(sel.locator('option')).toHaveCount(5);
    await sel.selectOption('v:Microsoft Pavel - Russian (Russia)');
    await card.getByTestId('snd-voice-rate').fill('1.5');
    await card.getByTestId('snd-voice-test').click();
    await expect.poll(() => page.evaluate(() => (window as unknown as { __spoken: unknown[] }).__spoken)).toEqual([
      { text: 'осталось 5 минут', voice: 'Microsoft Pavel - Russian (Russia)', rate: 1.5, pitch: 1 },
    ]);
    expect((await played(page))[0]).toMatchObject({ preset: null, voice: true, voiceName: 'Microsoft Pavel - Russian (Russia)', audio: false });
    // «только сигнал»
    await sel.selectOption('off');
    await expect(card.getByTestId('snd-voice-none')).toHaveText('Голос выключен — звучит только сигнал.');
    await card.getByTestId('snd-level-info').click();
    await expect.poll(() => played(page)).toHaveLength(2);
    expect((await played(page))[1]).toMatchObject({ voice: false, preset: 'rock', source: 'file:rock-info' });
    await page.reload();
    await expect(page.getByTestId('snd-voice')).toHaveValue('off');
    const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings')!).sounds);
    expect(saved).toMatchObject({ voice: false, voice_name: 'Microsoft Pavel - Russian (Russia)', voice_rate: 1.5 });
  });

  test('свой звук: выбор файла (мок pick_sound_file), проигрывание (read_sound → decodeAudioData), ошибки, удаление', async ({ page }) => {
    await openMain(page, 'settings', 'lang=en');
    const card = page.getByTestId('sound-card');
    // ошибки и отмена
    await page.evaluate(() => { (window as unknown as { __abyssMockPick?: string }).__abyssMockPick = 'too_big'; });
    await card.getByTestId('snd-custom-add').click();
    await expect(card.getByTestId('snd-custom-error')).toHaveText('The file is larger than 2 MB — pick a shorter one.');
    await page.evaluate(() => { (window as unknown as { __abyssMockPick?: string }).__abyssMockPick = 'cancel'; });
    await card.getByTestId('snd-custom-add').click();
    await expect(card.getByTestId('snd-custom-item')).toHaveCount(0);
    await page.evaluate(() => { delete (window as unknown as { __abyssMockPick?: string }).__abyssMockPick; });
    // «Свой файл…» прямо в строке уведомления — сразу назначается ему
    const one = card.locator('[data-testid="snd-time_left"][data-minutes="1"]');
    await one.getByTestId('snd-sound').selectOption('__pick');
    await expect(card.getByTestId('snd-custom-item')).toHaveCount(1);
    await expect(card.getByTestId('snd-custom-item')).toContainText('beep.wav');
    await expect(card.getByTestId('snd-custom-error')).toHaveCount(0);
    const id = await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings')!).sounds.custom[0].id as string);
    expect(id).toMatch(/^[0-9a-f]{32}\.wav$/);
    await expect(one.getByTestId('snd-sound')).toHaveValue(`custom:${id}`);
    await one.getByTestId('snd-test').click();
    await expect.poll(() => played(page)).toHaveLength(1);
    expect((await played(page))[0]).toMatchObject({ kind: 'time_left', custom: id, preset: null, source: `custom:${id}`, voice: false, audio: true });
    // другое уведомление может выбрать тот же файл из списка
    await expect(card.getByTestId('snd-forecast_danger').getByTestId('snd-sound').locator(`option[value="custom:${id}"]`)).toHaveText('♪ beep.wav');
    // удаление: файл и ссылки на него
    await card.getByTestId('snd-custom-delete').click();
    await expect(card.getByTestId('snd-custom-item')).toHaveCount(0);
    await expect(one.getByTestId('snd-sound')).toHaveValue('');
    expect(await page.evaluate((k) => localStorage.getItem(`mock-sound:${k}`), id)).toBeNull();
    const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings')!).sounds);
    expect(saved.custom).toEqual([]);
    expect(saved.alerts.some((a: { sound?: string }) => a.sound)).toBe(false);
  });

  test('свой звук звучит в оверлее (настоящее уведомление)', async ({ page }) => {
    await openMain(page, 'settings', 'lang=en');
    const card = page.getByTestId('sound-card');
    await card.getByTestId('snd-custom-add').click();
    await expect(card.getByTestId('snd-custom-item')).toHaveCount(1);
    const id = await page.evaluate(() => {
      const s = JSON.parse(localStorage.getItem('mock-settings')!);
      const id = s.sounds.custom[0].id as string;
      s.sounds.alerts = [{ kind: 'time_left', enabled: true, minutes: 9, sound: `custom:${id}` }];
      localStorage.setItem('mock-settings', JSON.stringify(s));
      localStorage.removeItem('abyss-sound-fired');
      return id;
    });
    await openOverlay(page, 'lang=en&w=overlay'); // другой адрес — новая страница (как отдельное окно), а не смена маршрута
    await page.keyboard.press('Shift'); // жест — разблокировать звук в браузере (в приложении не нужно)
    await expect.poll(() => played(page), { timeout: 10_000 }).toHaveLength(1);
    expect((await played(page))[0]).toMatchObject({ kind: 'time_left', custom: id, audio: true, voice: false });
  });

  test('Abyss Rock по умолчанию: «Проверить» играет музыкальный фрагмент своего уровня (same-origin /sounds/*.ogg)', async ({ page }) => {
    const urls: string[] = [];
    page.on('request', (r) => { if (r.url().includes('/sounds/')) urls.push(new URL(r.url()).pathname); });
    await openMain(page, 'settings', 'lang=en');
    const card = page.getByTestId('sound-card');
    await expect(card.getByTestId('snd-preset').locator('[data-preset="rock"]')).toHaveAttribute('aria-checked', 'true');
    await expect(card).toContainText('Short rock fragments');
    await card.getByTestId('snd-level-danger').click();
    await expect.poll(() => played(page)).toHaveLength(1);
    await card.getByTestId('snd-level-warn').click();
    await expect.poll(() => played(page)).toHaveLength(2);
    await card.getByTestId('snd-level-info').click();
    // rock-info.ogg грузится впервые, rock-danger — уже в кэше: без ожидания порядок зависел от скорости загрузки
    await expect.poll(() => played(page)).toHaveLength(3);
    await card.getByTestId('snd-forecast_danger').getByTestId('snd-test').click();
    await expect.poll(() => played(page)).toHaveLength(4);
    const log = await played(page);
    expect(log.map((x) => [x.tone, x.preset, x.source, x.audio, x.fallback ?? false])).toEqual([
      ['danger', 'rock', 'file:rock-danger', true, false],
      ['warn', 'rock', 'file:rock-warning', true, false],
      ['info', 'rock', 'file:rock-info', true, false],
      ['danger', 'rock', 'file:rock-danger', true, false],
    ]);
    // каждый файл загружен один раз (кэш AudioBuffer), только со своего origin
    expect([...new Set(urls)].sort()).toEqual(['/sounds/rock-danger.ogg', '/sounds/rock-info.ogg', '/sounds/rock-warning.ogg']);
    expect(urls.filter((u) => u === '/sounds/rock-danger.ogg')).toHaveLength(1);
    const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings') ?? 'null'));
    expect(saved).toBeNull(); // ничего не меняли — настройки не записаны
  });

  test('Abyss Rock: файл не загрузился / не декодировался → синтез «Мягкий» того же уровня', async ({ page, consoleErrors }) => {
    await page.route('**/sounds/rock-*.ogg', (r) => r.fulfill({ status: 200, contentType: 'audio/ogg', body: 'not an ogg file' }));
    await openMain(page, 'settings', 'lang=en');
    const card = page.getByTestId('sound-card');
    await card.getByTestId('snd-level-warn').click();
    await expect.poll(() => played(page)).toHaveLength(1);
    expect((await played(page))[0]).toMatchObject({ tone: 'warn', preset: 'rock', source: 'synth:soft', fallback: true, audio: true });
    // и в оверлее (настоящее уведомление)
    await page.unroute('**/sounds/rock-*.ogg');
    await page.route('**/sounds/rock-*.ogg', (r) => r.abort('failed'));
    await seed(page, ALERTS([9]));
    await openOverlay(page, 'lang=en&w=overlay');
    await page.keyboard.press('Shift');
    await expect.poll(() => played(page), { timeout: 10_000 }).toHaveLength(1);
    expect((await played(page))[0]).toMatchObject({ kind: 'time_left', tone: 'info', preset: 'rock', source: 'synth:soft', fallback: true });
    // ожидаемые сбои загрузки (сеть оборвана намеренно) — не ошибка теста; прочие ошибки консоли остаются
    const expected = (e: string) => e === 'Failed to load resource: net::ERR_FAILED';
    expect(consoleErrors.filter(expected).length).toBeGreaterThan(0);
    consoleErrors.splice(0, consoleErrors.length, ...consoleErrors.filter((e) => !expected(e)));
  });

  test('Abyss Rock: голос поверх фрагмента через ~1,2 с, заглушка в оверлее обрывает фрагмент и голос', async ({ page }) => {
    await page.addInitScript(() => {
      const voices = [{ name: 'Microsoft David - English (United States)', lang: 'en-US', localService: true, default: true, voiceURI: 'david' }];
      const w = window as unknown as { __spoken: { text: string; at: number }[]; __cancelled: number };
      w.__spoken = []; w.__cancelled = 0;
      class U { text: string; voice: unknown = null; lang = ''; volume = 1; rate = 1; pitch = 1; onend: unknown = null; onerror: unknown = null; constructor(t: string) { this.text = t; } }
      (window as unknown as { SpeechSynthesisUtterance: unknown }).SpeechSynthesisUtterance = U;
      Object.defineProperty(speechSynthesis, 'getVoices', { value: () => voices });
      Object.defineProperty(speechSynthesis, 'speak', { value: (u: U) => w.__spoken.push({ text: u.text, at: performance.now() }) });
      Object.defineProperty(speechSynthesis, 'cancel', { value: () => { w.__cancelled++; } });
    });
    const spoken = () => page.evaluate(() => (window as unknown as { __spoken: { text: string; at: number }[] }).__spoken);
    // «Проверить»: фрагмент, голос — через ~1,2 с после начала
    await openMain(page, 'settings', 'lang=en');
    const card = page.getByTestId('sound-card');
    const t0 = await page.evaluate(() => performance.now());
    await card.getByTestId('snd-level-warn').click();
    await expect.poll(spoken, { timeout: 5_000 }).toHaveLength(1);
    const [sp] = await spoken();
    expect(sp.text).toBe('5 minutes left');
    expect(sp.at - t0).toBeGreaterThan(1100);
    expect((await played(page))[0]).toMatchObject({ source: 'file:rock-warning', voice: true, audio: true });
    // оверлей: уведомление началось — кнопка звука глушит, голос уже не прозвучит
    await seed(page, ALERTS([9]));
    await openOverlay(page, 'lang=en&w=overlay');
    await page.keyboard.press('Shift');
    await expect.poll(() => played(page), { timeout: 10_000, intervals: [50] }).toHaveLength(1);
    expect((await played(page))[0]).toMatchObject({ source: 'file:rock-info', voice: true });
    await page.getByTestId('ov-sound').click();
    await expect(page.getByTestId('ov-sound')).toHaveClass(/off/);
    expect(await page.evaluate(() => (window as unknown as { __cancelled: number }).__cancelled)).toBeGreaterThan(0);
    await page.waitForTimeout(1600);
    expect(await spoken()).toEqual([]);
  });

  test('миграция: «soft» из 0.2.1 (без rev) → Abyss Rock; явный выбор сохраняется', async ({ page }) => {
    await seed(page, { preset: 'soft' });
    await openMain(page, 'settings', 'lang=en');
    await expect(page.getByTestId('snd-preset').locator('[data-preset="rock"]')).toHaveAttribute('aria-checked', 'true');
    await page.getByTestId('snd-preset').locator('[data-preset="soft"]').click();
    await page.reload();
    await expect(page.getByTestId('snd-preset').locator('[data-preset="soft"]')).toHaveAttribute('aria-checked', 'true');
    expect(await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings')!).sounds)).toMatchObject({ rev: 2, preset: 'soft' });
  });
});

import { test, expect, openMain, openOverlay } from './fixtures';
import type { Page } from '@playwright/test';

// Обмен результатами (мок сервера в src/mock.ts) и «Поддержать ISK».

const card = (page: Page) => page.getByTestId('share-card');
const mockShare = (page: Page) => page.evaluate(() => JSON.parse(localStorage.getItem('mock-share') ?? '{}'));

const mode = (page: Page, m: 'off' | 'ask' | 'always') => card(page).getByTestId(`share-mode-${m}`);
const sharing = (page: Page) => page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings') ?? '{}').sharing);
const sentCount = async (page: Page) => Object.values((await mockShare(page)).statuses ?? {}).filter((x: any) => x.status === 'sent').length;

test.describe('обмен результатами', () => {
  test('по умолчанию «Не делиться»: три карточки с описанием, «что входит» и «никогда не уходит» — без подключения', async ({ page }) => {
    await openMain(page, 'settings');
    const c = card(page);
    await expect(c.locator('h3')).toHaveText('Обмен результатами');
    await expect(c.getByTestId('share-modes').getByRole('radio')).toHaveCount(3);
    await expect(mode(page, 'off')).toHaveAttribute('aria-checked', 'true');
    await expect(mode(page, 'off')).toContainText('Не делиться');
    await expect(mode(page, 'off')).toContainText('по умолчанию');
    await expect(mode(page, 'off')).toContainText('Само ничего не отправляется');
    await expect(mode(page, 'ask')).toContainText('Спрашивать после каждого забега');
    await expect(mode(page, 'ask')).toContainText('Отправляется только то, что вы подтвердили');
    await expect(mode(page, 'always')).toContainText('Автоматически');
    await expect(mode(page, 'always')).toContainText('Каждый завершённый забег уходит сам');
    await expect(mode(page, 'ask')).toHaveAttribute('aria-checked', 'false');
    await expect(c.getByTestId('share-not-connected')).toContainText('Сервер не подключён — ничего не отправляется');
    await expect(c.getByTestId('share-on')).toHaveCount(0);
    // «Что входит в отправку» — независимо от режима и подключения
    const inc = c.getByTestId('share-include');
    for (const k of ['combat', 'fit', 'loot']) await expect(inc.getByTestId(`share-block-${k}`)).toBeChecked();
    await expect(inc).toContainText('урон по комнатам, угрозы, мобы');
    await expect(inc).toContainText('модули, дроны, текст EFT');
    await expect(inc).toContainText('предметы, ISK, филамент и расходники');
    await expect(inc.getByTestId('share-never')).toHaveText('Никогда не уходит: системы (станции, регионы), имена — ваши и чужие, корпорации, флот, точное время.');
    await inc.locator('label.toggle', { has: page.getByTestId('share-block-loot') }).click();
    await expect(inc.getByTestId('share-block-loot')).not.toBeChecked();
    expect(await sharing(page)).toMatchObject({ enabled: false, blocks: { combat: true, fit: true, loot: false } });
    // без подключения оверлей не спрашивает
    await openOverlay(page, 'mock=after');
    await page.waitForTimeout(1200);
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
  });

  test('первый выбор режима «Спрашивать»: что произойдёт → подключение; имя, блоки, «что хранится»; оверлей спрашивает', async ({ page }) => {
    await openMain(page, 'settings');
    const c = card(page);
    await mode(page, 'ask').click();
    // сначала — понятный текст, что именно произойдёт; ничего ещё не подключено
    const box = c.getByTestId('share-connect-box');
    await expect(box).toContainText('Подключение к серверу — что произойдёт');
    await expect(box).toContainText('Токен входа EVE персонажа Main Pilot один раз уйдёт на abyss-helper.example');
    await expect(box).toContainText('Сервер его не хранит');
    await expect(box).toContainText('под псевдонимом вида Pilot-7F3A');
    await expect(box.getByTestId('share-connect-after')).toContainText('без вашего ответа ничего не уходит');
    expect((await sharing(page))?.enabled ?? false).toBe(false);
    // отмена — остаётся «Не делиться»
    await box.getByTestId('share-connect-cancel').click();
    await expect(box).toHaveCount(0);
    await expect(mode(page, 'off')).toHaveAttribute('aria-checked', 'true');
    // подключаем
    await mode(page, 'ask').click();
    await c.getByTestId('share-connect').click();
    await expect(page.locator('.toast')).toContainText('Сервер подключён: Pilot-7F3A');
    await expect(mode(page, 'ask')).toHaveAttribute('aria-checked', 'true');
    await expect(c.getByTestId('share-connect-box')).toHaveCount(0);
    await expect(c.getByTestId('share-who')).toContainText('Вы на сервере как Pilot-7F3A');
    await expect(c.getByTestId('share-who')).toContainText('подключено через Main Pilot');
    expect(await sharing(page)).toMatchObject({ enabled: true, mode: 'ask' });
    // имя: занято → ошибка; своё — публичное имя
    await c.getByTestId('share-name').fill('Taken Name');
    await c.getByTestId('share-name-save').click();
    await expect(c.getByTestId('share-name-err')).toContainText('Это имя уже занято');
    await c.getByTestId('share-name').fill('Abyss Runner');
    await c.getByTestId('share-name-save').click();
    await expect(c.getByTestId('share-who')).toContainText('Вы на сервере как Abyss Runner');
    await expect(c.getByTestId('share-name-err')).toHaveCount(0);
    // режим (уже без подключения — сразу) и блоки сохраняются
    await mode(page, 'always').click();
    await expect(mode(page, 'always')).toHaveAttribute('aria-checked', 'true');
    await c.locator('label.toggle', { has: page.getByTestId('share-block-loot') }).click();
    await page.reload();
    await expect(mode(page, 'always')).toHaveAttribute('aria-checked', 'true');
    await expect(card(page).getByTestId('share-block-loot')).not.toBeChecked();
    await expect(card(page).getByTestId('share-block-fit')).toBeChecked();
    expect(await sharing(page)).toMatchObject({ enabled: true, mode: 'always', display_name: 'Abyss Runner', blocks: { combat: true, fit: true, loot: false } });
    // «Что хранится» — сводка и JSON
    await card(page).getByTestId('share-me').click();
    const me = card(page).getByTestId('share-me-view');
    await expect(me).toContainText('Публичное имя');
    await expect(me).toContainText('Abyss Runner');
    await expect(me).toContainText('только для дедупликации и банов');
    await expect(me.locator('details summary')).toHaveText('Ответ сервера (JSON)');
    await card(page).getByTestId('share-site').click();
  });

  test('три режима: «Не делиться» — тишина, «Спрашивать» — вопрос в оверлее, «Автоматически» — забег уходит сам', async ({ page }) => {
    // подключено, режим «Не делиться»: оверлей не спрашивает, ничего не уходит
    await openMain(page, 'settings', 'share=on&sharemode=off');
    await expect(mode(page, 'off')).toHaveAttribute('aria-checked', 'true');
    await expect(card(page).getByTestId('share-off-note')).toContainText('Подключение к серверу сохраняется');
    await expect(card(page).getByTestId('share-who')).toBeVisible();
    await openOverlay(page, 'mock=after&share=on');
    await page.waitForTimeout(1500);
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
    expect(await sentCount(page)).toBe(5);
    // «Спрашивать»: подключение уже есть — переключается сразу, оверлей спрашивает, без ответа ничего не уходит
    await openMain(page, 'settings', 'share=on');
    await mode(page, 'ask').click();
    await expect(mode(page, 'ask')).toHaveAttribute('aria-checked', 'true');
    await expect(card(page).getByTestId('share-connect-box')).toHaveCount(0);
    expect((await sharing(page)).mode).toBe('ask');
    await openOverlay(page, 'mock=after&share=on');
    await expect(page.getByTestId('ov-share-ask')).toContainText('Поделиться забегом?');
    await page.waitForTimeout(1200);
    expect(await sentCount(page)).toBe(5);
    // «Автоматически»: тот же забег уходит сам, с блоками из настроек (без лута), вопроса нет
    await openMain(page, 'settings', 'share=on');
    await card(page).locator('label.toggle', { has: page.getByTestId('share-block-loot') }).click();
    await mode(page, 'always').click();
    await expect(mode(page, 'always')).toHaveAttribute('aria-checked', 'true');
    await openOverlay(page, 'mock=after&share=on');
    await expect.poll(() => sentCount(page)).toBe(6);
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
    const st = await mockShare(page);
    expect(Object.values(st.sent_blocks)).toEqual([{ combat: true, fit: true, loot: false }]);
    // и обратно в «Не делиться»: подключение остаётся, режим сохраняется после перезагрузки
    await openMain(page, 'settings', 'share=on');
    await mode(page, 'off').click();
    await page.reload();
    await expect(mode(page, 'off')).toHaveAttribute('aria-checked', 'true');
    await expect(card(page).getByTestId('share-who')).toBeVisible();
    expect(await sharing(page)).toMatchObject({ enabled: true, mode: 'off' });
  });

  test('без адреса сервера в сборке (?server=none) — режимы обмена недоступны, поля адреса нет', async ({ page }) => {
    await openMain(page, 'settings', 'server=none');
    const c = card(page);
    await expect(c.getByTestId('share-no-server')).toBeVisible();
    await expect(mode(page, 'off')).toHaveAttribute('aria-checked', 'true');
    await expect(mode(page, 'ask')).toBeDisabled();
    await expect(mode(page, 'always')).toBeDisabled();
    await expect(c.getByTestId('share-connect')).toHaveCount(0);
    await expect(c.getByTestId('share-server')).toHaveCount(0);
  });

  test('адрес сервера сменить нельзя — раздела «Дополнительно» нет', async ({ page }) => {
    await openMain(page, 'settings');
    await expect(card(page).getByTestId('share-adv')).toHaveCount(0);
    await expect(card(page).getByTestId('share-server')).toHaveCount(0);
    await mode(page, 'always').click();
    await expect(card(page).getByTestId('share-connect-box')).toBeVisible();
    await expect(card(page).getByTestId('share-connect-after')).toContainText('каждый завершённый забег уходит сам');
    await expect(card(page).locator('input[type="url"], input[placeholder*="http"]')).toHaveCount(0);
  });

  test('подключение не прошло (?share=fail) — понятная ошибка, режим остаётся «Не делиться»', async ({ page }) => {
    await openMain(page, 'settings', 'share=fail');
    await mode(page, 'always').click();
    await card(page).getByTestId('share-connect').click();
    await expect(card(page).getByTestId('share-err')).toContainText('Сервер не принял вход');
    await expect(card(page).getByTestId('share-err')).toContainText('token expired');
    await expect(card(page).getByTestId('share-on')).toHaveCount(0);
    expect((await sharing(page))?.enabled ?? false).toBe(false);
    await card(page).getByTestId('share-connect-cancel').click();
    await expect(mode(page, 'off')).toHaveAttribute('aria-checked', 'true');
  });

  test('вопрос после забега: «Без лута» → в очередь → отправлен', async ({ page }) => {
    await openOverlay(page, 'mock=after&share=on');
    const ask = page.getByTestId('ov-share-ask');
    await expect(ask).toContainText('Поделиться забегом?');
    await expect(ask).toContainText('Gila');
    await expect(ask.locator('button')).toHaveText(['Всё', 'Без лута', 'Нет', 'Всегда']);
    await ask.getByTestId('ov-share-noloot').click();
    await expect(ask).toHaveCount(0);
    await expect.poll(() => sentCount(page)).toBe(6);
    // больше не спрашивает
    await page.reload();
    await expect(page.locator('.ov-card')).toBeVisible();
    await page.waitForTimeout(1200);
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
  });

  test('вопрос: «Нет» — не отправляется; «Всегда» — режим «Автоматически»', async ({ page }) => {
    await openOverlay(page, 'mock=after&share=on');
    await page.getByTestId('ov-share-no').click();
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
    const st = await mockShare(page);
    expect(Object.values(st.statuses).filter((x: any) => x.status === 'declined').length).toBe(2);
    // новая сессия — «Всегда»
    await page.evaluate(() => localStorage.clear());
    await openOverlay(page, 'mock=idle&share=on');
    await page.getByTestId('ov-share-always').click();
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
    await expect.poll(async () => (await sharing(page)).mode).toBe('always');
    await openMain(page, 'settings', 'share=on');
    await expect(mode(page, 'always')).toHaveAttribute('aria-checked', 'true');
  });

  test('вопрос скрывается сам через 2 минуты (= «Нет»)', async ({ page }) => {
    await page.clock.install();
    await openOverlay(page, 'mock=after&share=on');
    await expect(page.getByTestId('ov-share-ask')).toBeVisible();
    await page.clock.runFor(125_000);
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
    const st = await mockShare(page);
    expect(Object.values(st.statuses).filter((x: any) => x.status === 'declined').length).toBe(2);
  });

  test('«Забеги»: значки отправлен / в очереди / ошибка / не отправлялся; ошибка → «Повторить…»', async ({ page }) => {
    await openMain(page, 'runs', 'share=on');
    const marks = page.getByTestId('share-st');
    await expect(marks.first()).toBeVisible();
    for (const k of ['sent', 'queued', 'error', 'none']) await expect(page.locator(`[data-testid="share-st"][data-status="${k}"]`).first()).toBeVisible();
    await expect(page.locator('[data-testid="share-st"][data-status="sent"]').first()).toHaveAttribute('title', 'отправлен');
    // ошибка: текст сервера в деталях, «Повторить…» открывает то же окно
    await page.locator('.run-row', { has: page.locator('[data-status="error"]') }).first().click();
    const box = page.getByTestId('share-box');
    await expect(box).toContainText('ошибка');
    await expect(box).toContainText('HTTP 422');
    await expect(box.getByTestId('share-run')).toHaveText('Повторить…');
    await box.getByTestId('share-run').click();
    await page.getByTestId('share-send').click();
    await expect(page.getByTestId('share-dialog')).toHaveCount(0);
    await expect(box).toContainText('отправлен');
    await expect(box.getByTestId('share-run')).toHaveText('Отправить заново…');
  });

  test('квота забегов на сервере (429 quota_*): понятная ошибка «превышен лимит забегов» вместо кода', async ({ page }) => {
    await openMain(page, 'runs', 'share=on&sharequota=1');
    await page.locator('.run-row', { has: page.locator('[data-status="error"]') }).first().click();
    const box = page.getByTestId('share-box');
    await expect(box).toContainText('ошибка');
    await expect(box.getByTestId('share-quota')).toHaveText('Превышен лимит забегов — сервер не принял этот забег');
    await expect(box).not.toContainText('quota_hour');
    await openMain(page, 'runs', 'lang=en&share=on&sharequota=1');
    await page.locator('.run-row', { has: page.locator('[data-status="error"]') }).first().click();
    await expect(page.getByTestId('share-quota')).toHaveText('Run limit exceeded — the server did not accept this run');
  });

  test('ручная отправка: блоки именно для этого забега (по умолчанию из настроек), предпросмотр и JSON, «Отмена»', async ({ page }) => {
    // в настройках лут выключен; режим «Не делиться» — ручная отправка работает в любом режиме
    await openMain(page, 'settings', 'share=on&sharemode=off');
    await card(page).locator('label.toggle', { has: page.getByTestId('share-block-loot') }).click();
    await expect(card(page).getByTestId('share-block-loot')).not.toBeChecked();
    await openMain(page, 'runs', 'share=on&sharemode=off');
    const row = page.locator('.run-row', { has: page.locator('[data-status="none"]') }).first();
    await row.click();
    const box = page.getByTestId('share-box');
    await expect(box).toContainText('не отправлялся');
    await expect(box.getByTestId('share-run')).toHaveText('Поделиться…');
    await box.getByTestId('share-run').click();
    const d = page.getByTestId('share-dialog');
    await expect(d).toContainText('Поделиться забегом');
    await expect(d.getByTestId('share-dialog-connect')).toHaveCount(0);
    // блоки по умолчанию — из настроек: лут выключен
    await expect(d.getByTestId('share-run-block-combat')).toBeChecked();
    await expect(d.getByTestId('share-run-block-fit')).toBeChecked();
    await expect(d.getByTestId('share-run-block-loot')).not.toBeChecked();
    // предпросмотр: кратко по блокам
    await expect(d.getByTestId('share-preview-base')).toContainText(/час начала \d{4}-\d\d-\d\d \d\d:00 UTC · \d+:\d\d · комнат: \d/);
    await expect(d.getByTestId('share-preview-combat')).toHaveText(/комнат с боем: \d, мобов: \d+/);
    await expect(d.getByTestId('share-preview-loot')).toHaveText('не входит');
    await expect(d.getByTestId('share-never')).toContainText('системы (станции, регионы), имена');
    // раскрываемый JSON пакета: без лута, без имён и систем
    const json = d.getByTestId('share-preview-json');
    await expect(json.locator('pre')).toBeHidden();
    await json.locator('summary').click();
    const p1 = JSON.parse(await json.locator('pre').innerText());
    expect(p1.loot).toBeNull();
    expect(p1.rooms[0]).toHaveProperty('dmg_out');
    expect(p1.started_hour).toMatch(/T\d\d:00:00Z$/);
    expect(Object.keys(p1)).not.toEqual(expect.arrayContaining(['char_name']));
    for (const bad of ['Main Pilot', 'Alt Pilot', 'Other Pilot', 'entry_system', 'char_id', 'Dodixie', 'Jita']) expect(JSON.stringify(p1)).not.toContain(bad);
    // меняем блоки ИМЕННО для этого забега: лут — да, бой — нет; предпросмотр и JSON обновляются
    await d.locator('label.toggle', { has: page.getByTestId('share-run-block-loot') }).click();
    await d.locator('label.toggle', { has: page.getByTestId('share-run-block-combat') }).click();
    await expect(d.getByTestId('share-preview-combat')).toHaveText('не входит');
    const fitState = await d.getByTestId('share-preview-fit').getAttribute('data-state');
    const lootState = await d.getByTestId('share-preview-loot').getAttribute('data-state');
    expect(['on', 'none']).toContain(lootState);
    if (lootState === 'on') await expect(d.getByTestId('share-preview-loot')).toHaveText(/предметов: \d+, лут .+ ISK, филамент −/);
    else await expect(d.getByTestId('share-preview-loot')).toContainText('нет данных');
    if (fitState === 'on') await expect(d.getByTestId('share-preview-fit')).toContainText('модулей —');
    else await expect(d.getByTestId('share-preview-fit')).toContainText('нет данных — фит этого забега не снят');
    await expect.poll(async () => JSON.parse(await json.locator('pre').innerText()).rooms[0].dmg_out).toBeUndefined();
    // «Отмена» — ничего не ушло
    const before = await mockShare(page);
    await d.getByTestId('share-cancel').click();
    await expect(d).toHaveCount(0);
    expect((await mockShare(page)).statuses).toEqual(before.statuses);
    await expect(box).toContainText('не отправлялся');
    // снова открыть: выбор не сохраняется — опять из настроек; на этот раз отправляем с другими блоками
    await box.getByTestId('share-run').click();
    await expect(d.getByTestId('share-run-block-loot')).not.toBeChecked();
    await expect(d.getByTestId('share-run-block-combat')).toBeChecked();
    await d.locator('label.toggle', { has: page.getByTestId('share-run-block-loot') }).click();
    await d.locator('label.toggle', { has: page.getByTestId('share-run-block-fit') }).click();
    await expect(d.getByTestId('share-preview-fit')).toHaveText('не входит');
    await d.getByTestId('share-send').click();
    await expect(d).toHaveCount(0);
    await expect(box).toContainText(/в очереди|отправлен/);
    await expect(box).toContainText('отправлен');
    const st = await mockShare(page);
    expect(Object.values(st.sent_blocks)).toEqual([{ combat: true, fit: false, loot: true }]);
    // настройки не изменились: лут по умолчанию по-прежнему выключен, режим — «Не делиться»
    expect(await sharing(page)).toMatchObject({ mode: 'off', blocks: { combat: true, fit: true, loot: false } });
    // уже отправлен — можно отправить заново (сервер заменит забег)
    await box.getByTestId('share-run').click();
    await expect(d.getByTestId('share-resend-note')).toContainText('повторная отправка заменит его на сервере целиком');
    await d.getByTestId('share-dialog-close').click();
  });

  test('ручная отправка без подключения: предлагает подключить с понятным текстом; режим остаётся «Не делиться»', async ({ page }) => {
    await openMain(page, 'runs');
    await expect(page.locator('.run-row').first()).toBeVisible();
    await expect(page.getByTestId('share-st')).toHaveCount(0); // значков нет, пока сервер не подключён
    await page.locator('.run-row:not(.grp)').nth(2).click(); // одиночный забег (группа уходит целиком — см. runs-group.spec)
    const box = page.getByTestId('share-box');
    await box.getByTestId('share-run').click();
    const d = page.getByTestId('share-dialog');
    // предпросмотр доступен и без подключения
    await expect(d.getByTestId('share-preview-base')).toContainText('час начала');
    await expect(d.getByTestId('share-send')).toHaveCount(0);
    const con = d.getByTestId('share-dialog-connect');
    await expect(con).toContainText('Сервер не подключён.');
    await expect(con).toContainText('Токен входа EVE персонажа Main Pilot один раз уйдёт на abyss-helper.example');
    await expect(con.getByTestId('share-connect-after')).toContainText('уйдёт только забег, которым вы делитесь сейчас');
    await expect(con.getByTestId('share-connect')).toHaveText('Подключить и отправить');
    await con.getByTestId('share-connect').click();
    await expect(d).toHaveCount(0);
    await expect(box).toContainText('отправлен');
    expect(await sentCount(page)).toBe(1);
    // подключение из ручной отправки не включает ни вопрос, ни автоотправку
    expect(await sharing(page)).toMatchObject({ enabled: true, mode: 'off' });
    await openMain(page, 'settings');
    await expect(mode(page, 'off')).toHaveAttribute('aria-checked', 'true');
    await expect(card(page).getByTestId('share-who')).toContainText('Pilot-7F3A');
    await openOverlay(page, 'mock=after');
    await page.waitForTimeout(1200);
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
  });

  test('ручная отправка без адреса сервера (?server=none) — отправить нельзя, причина видна', async ({ page }) => {
    await openMain(page, 'runs', 'server=none');
    await page.locator('.run-row').nth(2).click();
    await page.getByTestId('share-box').getByTestId('share-run').click();
    const d = page.getByTestId('share-dialog');
    await expect(d.getByTestId('share-no-server')).toContainText('В этой сборке нет адреса сервера');
    await expect(d.getByTestId('share-send')).toHaveCount(0);
    await expect(d.getByTestId('share-connect')).toHaveCount(0);
    await d.getByTestId('share-connect-cancel').click();
    await expect(d).toHaveCount(0);
  });

  test('«Удалить мои данные на сервере» — с подтверждением; «Отключить от сервера»', async ({ page }) => {
    await openMain(page, 'settings', 'share=on');
    const c = card(page);
    await expect(c.getByTestId('share-status')).toContainText('Отправлено 5 · в очереди 1 · ошибок 1');
    await c.getByTestId('share-delete').click();
    const conf = c.getByTestId('share-delete-confirm');
    await expect(conf).toContainText('Это нельзя отменить');
    await conf.getByTestId('share-delete-no').click();
    await expect(conf).toHaveCount(0);
    await expect(c.getByTestId('share-who')).toBeVisible();
    await c.getByTestId('share-delete').click();
    await c.getByTestId('share-delete-yes').click();
    await expect(page.locator('.toast')).toContainText('Ваши данные на сервере удалены');
    await expect(c.getByTestId('share-on')).toHaveCount(0);
    await expect(mode(page, 'off')).toHaveAttribute('aria-checked', 'true');
    const st = await mockShare(page);
    expect(st.statuses).toEqual({});
    await openMain(page, 'runs', 'share=on');
    await expect(page.locator('.run-row').first()).toBeVisible();
    await expect(page.getByTestId('share-st')).toHaveCount(0);
    // снова подключить (выбором режима) и отключить: режим снова «Не делиться»
    await openMain(page, 'settings');
    await mode(page, 'ask').click();
    await card(page).getByTestId('share-connect').click();
    await expect(card(page).getByTestId('share-who')).toContainText('Pilot-7F3A');
    await expect(card(page).getByTestId('share-disconnect')).toHaveText('Отключить от сервера');
    await card(page).getByTestId('share-disconnect').click();
    await expect(card(page).getByTestId('share-on')).toHaveCount(0);
    await expect(mode(page, 'off')).toHaveAttribute('aria-checked', 'true');
    expect((await sharing(page)).enabled).toBe(false);
  });

  test('английский интерфейс: режимы, ручная отправка, «Delete my data on the server», вопрос в оверлее', async ({ page }) => {
    await openMain(page, 'settings', 'lang=en&share=on');
    const c = card(page);
    await expect(c.locator('h3')).toHaveText('Sharing');
    await expect(mode(page, 'off')).toContainText('Don’t share');
    await expect(mode(page, 'ask')).toContainText('Ask after every run');
    await expect(mode(page, 'always')).toContainText('Automatically');
    await expect(c.getByTestId('share-never')).toContainText('Never sent: systems (stations, regions), names');
    await expect(c.getByTestId('share-delete')).toHaveText('Delete my data on the server');
    await expect(c.getByTestId('share-site')).toHaveText('View common statistics');
    expect(await c.innerText()).not.toMatch(/[А-Яа-яЁё]/);
    await openMain(page, 'runs', 'lang=en&share=on');
    await page.locator('.run-row', { has: page.locator('[data-status="none"]') }).first().click();
    await page.getByTestId('share-box').getByTestId('share-run').click();
    const d = page.getByTestId('share-dialog');
    await expect(d).toContainText('Share this run');
    await expect(d.getByTestId('share-preview-base')).toContainText('start hour');
    await expect(d.getByTestId('share-send')).toHaveText('Send');
    await d.getByTestId('share-preview-json').locator('summary').click();
    expect(await d.evaluate((el) => [...el.querySelectorAll('*')].filter((x) => !x.closest('[data-raw]')).map((x) => [...x.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join('')).join(' '))).not.toMatch(/[А-Яа-яЁё]/);
    await d.getByTestId('share-cancel').click();
    await openOverlay(page, 'lang=en&mock=after&share=on');
    await expect(page.getByTestId('ov-share-ask')).toContainText('Share this run?');
    await expect(page.getByTestId('ov-share-ask').locator('button')).toHaveText(['All', 'No loot', 'No', 'Always']);
  });
});

test.describe('«Поддержать ISK»', () => {
  test('без имени персонажа для донатов (?donate=none) — кнопки нет', async ({ page }) => {
    await openMain(page, 'settings', 'donate=none');
    await expect(page.getByTestId('share-card')).toBeVisible();
    await expect(page.getByTestId('donate-link')).toHaveCount(0);
    await expect(page.getByTestId('donate-card')).toHaveCount(0);
  });

  test('панель: текст, «Скопировать имя», «Открыть в игре» (первый раз — вход с правом), ссылки', async ({ page, context }) => {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await openMain(page, 'now');
    await expect(page.getByTestId('donate-panel')).toHaveCount(0);
    await page.getByTestId('donate-link').click();
    const p = page.getByTestId('donate-panel');
    await expect(p).toContainText('Поддержать проект ISK: перевод персонажу Abyss Helper Fund в игре.');
    await expect(p).toContainText('Хочешь анонимно — напиши в причине anon');
    await p.getByTestId('donate-copy').click();
    await expect(p.getByTestId('donate-msg')).toContainText('Имя скопировано');
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('Abyss Helper Fund');
    await p.getByTestId('donate-open').click();
    await expect(p.getByTestId('donate-msg')).toContainText('Право выдано');
    await p.getByTestId('donate-open').click();
    await expect(p.getByTestId('donate-msg')).toHaveText('Открыто в клиенте игры');
    await expect(p.getByTestId('donate-boosty')).toBeVisible();
    await expect(p.getByTestId('donate-github')).toHaveCount(0);
    await p.getByTestId('donate-close').click();
    await expect(p).toHaveCount(0);
    // в оверлее — нет
    await openOverlay(page);
    await expect(page.getByTestId('donate-link')).toHaveCount(0);
  });

  test('игра не запущена (?donate=fail) — понятный текст; строка в «Настройках»', async ({ page }) => {
    await openMain(page, 'settings', 'donate=fail');
    await page.getByTestId('donate-settings').click();
    const p = page.getByTestId('donate-panel');
    await p.getByTestId('donate-open').click();
    await expect(p.getByTestId('donate-msg')).toContainText('Игра не запущена этим персонажем');
  });

  test('«Поделиться» есть прямо в строке забега — окно открывается без раскрытия', async ({ page }) => {
    await openMain(page, 'runs', 'share=on');
    const btn = page.getByTestId('share-row').first();
    await expect(btn).toBeVisible();
    await btn.click();
    await expect(page.getByTestId('share-dialog')).toContainText('Поделиться забегом');
    // строка при этом не раскрылась
    await expect(page.getByTestId('share-box')).toHaveCount(0);
  });
});

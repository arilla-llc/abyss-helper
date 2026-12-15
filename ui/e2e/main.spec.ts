import { test, expect, openMain } from './fixtures';

test.describe('главное окно', () => {
  test('навигация по четырём вкладкам', async ({ page }) => {
    await openMain(page);
    const tabs: [string, string][] = [['Забеги', 'runs'], ['Статистика', 'stats'], ['Настройки', 'settings'], ['Сейчас', 'now']];
    for (const [label, id] of tabs) {
      await page.locator('nav.side .nav', { hasText: label }).click();
      await expect(page.locator('.content h1')).toHaveText(label);
      await expect(page.locator('nav.side .nav.active')).toContainText(label);
      expect(new URL(page.url()).hash).toBe(`#/main/${id}`);
    }
    // открытие по ссылке сразу на вкладке
    await openMain(page, 'stats');
    await expect(page.locator('.content h1')).toHaveText('Статистика');
    await expect(page.locator('.side-foot .logs-state')).toContainText('Логи читаются');
  });
});

test.describe('«Сейчас»', () => {
  test('забег идёт: короткая строка «в абиссе», чек-лист у второго персонажа; карточки входа нет', async ({ page }) => {
    await openMain(page, 'now');
    await expect(page.locator('nav .badge')).toHaveText('1');
    // идущий забег — одна строка, подробности в оверлее (большой карточки нет)
    const row = page.getByTestId('in-abyss');
    await expect(row).toHaveCount(1);
    await expect(row).toContainText('Main Pilot');
    await expect(row).toContainText('в абиссе, комната 2/3');
    await expect(row).toContainText('см. оверлей');
    await expect(row.getByTestId('room-t')).toContainText('дольше обычного на');
    await expect(page.locator('.card.live')).toHaveCount(0);
    // Alt — между забегами: чек-лист, копии трюма нет, EVE API устарел; у Ishtar своих копий нет —
    // расход по «любому кораблю этого тира» (откат), сколько в трюме — неизвестно
    const ready = page.getByTestId('ready');
    await expect(ready).toHaveCount(1);
    await expect(ready.locator('h3')).toHaveText('Alt Pilot');
    await expect(ready.getByTestId('chk-cargo')).toHaveClass(/bad/);
    await expect(ready.getByTestId('chk-esi')).toContainText('устарел');
    await expect(ready.getByTestId('chk-supply')).toContainText('не знаю, сколько в трюме');
    await expect(ready.getByTestId('supply-diag')).toContainText(/по \d+ забег\S* с копиями до\/после \(любой корабль · T5\)/);
    await expect(ready.getByTestId('supply-diag')).toContainText(/за 7 дней с копиями \d+ из \d+/);
    // «Сегодня»: пять плиток, ISK в час — отдельной крупной
    await expect(page.locator('.kpis .kpi')).toHaveCount(5);
    await expect(page.getByTestId('today-iskh').locator('.kpi-value')).toHaveText(/млн|тыс\.|—/);
    await expect(page.getByTestId('esi-connect')).toHaveCount(0);
  });

  test('лишнего персонажа можно скрыть из «Сейчас» и вернуть (?mock=idle)', async ({ page }) => {
    await openMain(page, 'now', 'mock=idle');
    await expect(page.getByTestId('ready')).toHaveCount(2);
    await page.getByTestId('ready').filter({ hasText: 'Alt Pilot' }).getByTestId('hide-char').click();
    await expect(page.getByTestId('ready')).toHaveCount(1);
    // последнего не скрыть — кнопки нет
    await expect(page.getByTestId('hide-char')).toHaveCount(0);
    const h = page.getByTestId('hidden-chars');
    await expect(h).toContainText('Alt Pilot');
    await h.getByRole('button').click();
    await expect(page.getByTestId('ready')).toHaveCount(2);
    await expect(h).toHaveCount(0);
  });

  test('«Готов к заходу?» (?mock=idle): трюм, филамент, API, фит, ⚠ заряды', async ({ page }) => {
    await openMain(page, 'now', 'mock=idle');
    await expect(page.getByTestId('in-abyss')).toHaveCount(0);
    const card = page.getByTestId('ready').filter({ hasText: 'Main Pilot' });
    await expect(card.getByTestId('chk-cargo')).toHaveClass(/ok/);
    await expect(card.getByTestId('chk-cargo')).toContainText('Трюм скопирован');
    await expect(card.getByTestId('chk-filament')).toContainText('Chaotic Electrical');
    await expect(card.getByTestId('chk-filament')).toContainText('4 шт. по копии трюма');
    await expect(card.getByTestId('chk-esi')).toContainText('EVE API подключён');
    // фит раскрывается
    const fit = card.getByTestId('chk-fit').locator('button');
    await expect(fit).toContainText(/фит [0-9A-F]{4}/);
    await fit.click();
    await expect(card.locator('.fit-panel .fit-view')).toBeVisible();
    // заряды: может не хватить (с вычетом заряженного в оружие)
    const sup = card.getByTestId('chk-supply');
    await expect(sup).toHaveClass(/warn/);
    const warn = sup.getByTestId('supply-warn').first();
    await expect(warn).toContainText('Caldari Navy Scourge Light Missile: максимум тратил');
    await expect(warn).toContainText('в трюме 1 840 (+80 в оружии) — может не хватить');
    await expect(sup.getByTestId('supply-diag')).toContainText(/с копиями до\/после \(фит [0-9A-F]{4}\)/);
    await sup.getByRole('button', { name: /все расходники/ }).click();
    await expect(sup.locator('.st-row')).toHaveCount(3);
    await expect(sup.locator('.st-row.s-short')).toHaveCount(1);
    // у второго персонажа копии трюма нет
    const alt = page.getByTestId('ready').filter({ hasText: 'Alt Pilot' });
    await expect(alt.getByTestId('chk-cargo')).toContainText('После последнего забега копии трюма не было');
  });

  test('разбор последнего забега (?mock=idle): итог, комнаты, угрозы, расход, лут', async ({ page }) => {
    await openMain(page, 'now', 'mock=idle');
    const rv = page.getByTestId('last-run');
    await expect(rv).toContainText('Main Pilot');
    await expect(rv.locator('.loot-sum')).toContainText('итог');
    // расходники — минус в итоге забега
    await expect(rv.getByTestId('loot-supplies')).toHaveText(/^−\d/);
    await expect(rv.locator('.loot-src')).toContainText('копии трюма');
    const rooms = rv.getByTestId('review-room');
    await expect(rooms).toHaveCount(3);
    await expect(rooms.first().locator('.rv-fill')).toBeVisible();
    await expect(rv.locator('.rv-threats').first()).toBeVisible();
    // предметы лута раскрываются
    const btn = rv.locator('.run-loot .link-btn');
    await expect(btn).toHaveText(/^предметы \(\d+\)$/);
    const n = Number((await btn.textContent())!.match(/\d+/)![0]);
    await btn.click();
    await expect(rv.locator('.loot-items .li-row')).toHaveCount(n);
    await expect(rv.locator('.loot-items .li-row.burn').first()).toContainText('филамент сожжён');
    // те же расходники, что в «Расход за забег»
    const nUse = await rv.getByTestId('review-use').locator('.use-chip').count();
    expect(nUse).toBeGreaterThan(0);
    await expect(rv.locator('.loot-items .li-row.supply')).toHaveCount(nUse);
    await expect(rv.locator('.loot-items .li-row', { hasText: 'Blueprint' })).toContainText('без цены');
    await expect(rv.locator('.loot-items .li-row', { hasText: 'Chaotic Electrical Filament' })).toContainText('+');
    await btn.click();
    await expect(rv.locator('.loot-items')).toHaveCount(0);
  });

  test('итог дня раскрывается подсказкой', async ({ page }) => {
    await openMain(page, 'now', 'mock=idle');
    const trig = page.locator('.isk-today .pop-trigger');
    await trig.click();
    await expect(page.locator('.isk-today .pop .tb')).toContainText('Выпало');
    await expect(page.locator('.isk-today .pop .tb')).toContainText('Расходники');
  });

  test('карточка входа в EVE (?esi=none): вход, ожидание, исчезновение', async ({ page }) => {
    await openMain(page, 'now', 'esi=none');
    const card = page.getByTestId('esi-connect');
    await expect(card).toContainText('Подключи персонажа через EVE — будет профит, лут и фит');
    await card.getByRole('button', { name: 'Войти через EVE' }).click();
    await expect(card).toContainText('Ждём подтверждения в браузере');
    await expect(card.getByRole('button', { name: 'Ждём вход…' })).toBeDisabled();
    await expect(card).toBeHidden();
  });

  test('карточка входа: ошибка входа (?esi=none&login=fail)', async ({ page }) => {
    await openMain(page, 'now', 'esi=none&login=fail');
    const card = page.getByTestId('esi-connect');
    await card.getByRole('button', { name: 'Войти через EVE' }).click();
    await expect(card.locator('.hint.bad')).toContainText('не подтверждён');
    await expect(card.getByRole('button', { name: 'Войти через EVE' })).toBeEnabled();
  });

  test('карточка входа: «подробнее» ведёт в «Настройки»; вход устарел (?esi=expired)', async ({ page }) => {
    await openMain(page, 'now', 'esi=expired');
    const card = page.getByTestId('esi-connect');
    await expect(card).toContainText('устарел');
    await card.getByRole('button', { name: 'Подробнее' }).click();
    await expect(page.locator('.content h1')).toHaveText('Настройки');
    await expect(page.locator('.esi-err').first()).toContainText('вход устарел');
  });
});

test.describe('«Забеги»', () => {
  test('раскрытие забега, комнаты с врагами, лут, доля 1/3', async ({ page }) => {
    await openMain(page, 'runs');
    await expect(page.locator('.day').first()).toBeVisible();
    const row = page.locator('.run-row').first();
    await row.click();
    await expect(row).toHaveClass(/open/);
    const detail = page.locator('.run-detail');
    await expect(detail).toHaveCount(1);
    await expect(detail.locator('.rd-row')).toHaveCount(3);

    // комната → полный список врагов
    const room = detail.locator('.rd-row').first();
    const short = (await room.locator('.en').textContent())!;
    const types = Number(short.match(/(\d+) тип/)![1]);
    await room.click();
    await expect(detail.locator('.rd-enemies .re-row')).toHaveCount(types);
    await expect(detail.locator('.rd-enemies .re-head')).toContainText('Что делает');
    await room.click();
    await expect(detail.locator('.rd-enemies')).toHaveCount(0);

    // лут забега
    await expect(detail.locator('.rd-loot .loot-items .li-row').first()).toBeVisible();

    // доля: в абисс входит максимум 3 корабля — варианты только 1, 2, 3; делили на троих
    const share = detail.locator('.rd-share');
    await expect(share).toContainText('Делили лут');
    await expect(share.locator('.seg-mini button')).toHaveText(['1', '2', '3']);
    await share.locator('.seg-mini button', { hasText: '3' }).click();
    await expect(share.locator('.share-tag')).toHaveText('ваша доля 1/3');
    await expect(row.locator('.share-mark')).toHaveText('1/3');
    await share.getByRole('button', { name: 'сбросить' }).click();
    await expect(share.locator('.share-tag')).toHaveCount(0);

    // повторный клик сворачивает
    await row.click();
    await expect(page.locator('.run-detail')).toHaveCount(0);
  });

  test('правка тира забега', async ({ page }) => {
    await openMain(page, 'runs');
    const row = page.locator('.run-row').nth(1);
    const chip = row.locator('.chip.tier');
    await chip.click();
    const ed = page.locator('.run-tier-edit');
    await expect(ed).toBeVisible();
    await expect(row).not.toHaveClass(/open/); // клик по тиру не раскрывает забег
    await ed.locator('.fil-cell[title$=" Exotic Filament"]', { hasText: '6' }).click();
    await expect(ed).toHaveCount(0);
    await expect(chip).toContainText('T6');
    await expect(chip).toHaveClass(/sure/);
    // вернуть автоматический
    await chip.click();
    await page.locator('.run-tier-edit .fil-reset').click();
    await expect(chip).not.toContainText('T6');
  });

  test('фильтр по персонажу', async ({ page }) => {
    await openMain(page, 'runs');
    const all = await page.locator('.run-row').count();
    await page.locator('.page-head .seg button', { hasText: 'Alt Pilot' }).click();
    await expect.poll(() => page.locator('.run-row').count()).toBeLessThan(all);
    // одиночный забег — имя в строке; группа своих окон — полные имена участников в подсказке
    for (const c of await page.locator('.run-row .char').all()) expect(`${await c.textContent()} ${await c.getAttribute('title') ?? ''}`).toContain('Alt Pilot');
  });
});

test.describe('«Статистика»', () => {
  test('переключатели, блоки по фитам и мобам, подсказка «Сегодня»', async ({ page }) => {
    await openMain(page, 'stats');
    const h2 = page.locator('.panel h2');
    // по умолчанию — только точный учёт: переключателя «Заработано / Деньги» нет
    await expect(h2.filter({ hasText: 'Профит по дням' })).toBeVisible();
    await expect(page.locator('.profit-bar .seg')).toHaveCount(0);
    // ISK в час — первая плитка второго ряда
    await expect(page.locator('.kpis.isk .kpi').first()).toHaveAttribute('data-testid', 'stats-iskh');
    await expect(h2.filter({ hasText: 'Что выпало' })).toBeVisible();
    await expect(h2.filter({ hasText: 'По фитам' })).toBeVisible();
    await expect(h2.filter({ hasText: 'По мобам' })).toBeVisible();
    await expect(h2.filter({ hasText: 'По тирам' })).toBeVisible();

    // расход за забег: по кораблю и тиру — среднее, максимум, p90
    const use = page.getByTestId('use-stats');
    await expect(use.locator('h2')).toContainText('Расход за забег');
    const gila = use.locator('.use-group', { has: page.locator('.use-gh', { hasText: 'Gila' }) }).first();
    await expect(gila.locator('.use-head')).toContainText('Максимум');
    await expect(gila.locator('.use-row:not(.use-head)', { hasText: 'Caldari Navy Scourge Light Missile' })).toBeVisible();
    await expect(use).toContainText('Nanite Repair Paste');

    // оценка по истории продаж — по переключателю; тогда «Заработано / Деньги»
    await page.getByTestId('acct').locator('label.toggle').click();
    await expect(h2.filter({ hasText: 'Заработано по дням' })).toBeVisible();
    await page.locator('.profit-bar .seg button', { hasText: 'Деньги' }).click();
    await expect(h2.filter({ hasText: 'Деньги по дням' })).toBeVisible();
    await page.locator('.profit-bar .seg button', { hasText: 'Заработано' }).click();
    await expect(h2.filter({ hasText: 'Заработано по дням' })).toBeVisible();

    // тиры
    const filters = page.locator('.page-head .filters');
    await filters.locator('button', { hasText: /^T5$/ }).click();
    await expect(page.locator('.kpi-label', { hasText: 'Профит · T5' })).toBeVisible();
    await expect(page.getByTestId('stats-iskh').locator('.kpi-label')).toHaveText('ISK в час · T5');
    await expect(h2.filter({ hasText: 'Заработано по дням' })).toContainText('T5');
    await filters.locator('button', { hasText: 'Все T' }).click();
    await expect(page.locator('.kpi-label', { hasText: /^Профит$/ })).toBeVisible();

    // периоды
    const total = page.locator('.kpi', { hasText: 'Всего забегов' }).locator('.kpi-value');
    const all = Number(await total.textContent());
    await filters.locator('button', { hasText: '7 дней' }).click();
    await expect(filters.locator('button.on', { hasText: '7 дней' })).toBeVisible();
    await expect.poll(async () => Number(await total.textContent())).toBeLessThanOrEqual(all);
    await filters.locator('button', { hasText: '30 дней' }).click();
    await expect(filters.locator('button.on', { hasText: '30 дней' })).toBeVisible();
    await filters.locator('button', { hasText: 'Всё' }).click();
    await expect(total).toHaveText(String(all));

    // «Начало учёта»: с сегодня — только сегодняшние забеги; сброс — снова всё время
    const acct = page.getByTestId('acct');
    await expect(acct.getByTestId('acct-from')).toHaveText('всё время');
    await acct.getByRole('button', { name: 'Считать с сегодня' }).click();
    await expect(acct.getByTestId('acct-from')).toHaveText(/^с \d\d\.\d\d$/);
    await expect.poll(async () => Number(await total.textContent())).toBeLessThan(all);
    await acct.getByRole('button', { name: 'Сбросить — всё время' }).click();
    await expect(acct.getByTestId('acct-from')).toHaveText('всё время');
    await expect(total).toHaveText(String(all));

    // «Сегодня» — наведение показывает разбивку
    await page.locator('.today-chip .pop-trigger').hover();
    const pop = page.locator('.today-chip .pop .tb');
    await expect(pop).toBeVisible();
    await expect(pop.locator('.tb-head')).toContainText('Сегодня');
    await expect(pop).toContainText('Выпало');
  });
});

test.describe('«Настройки»', () => {
  test('EVE API: встроенный Client ID и «Дополнительно»', async ({ page }) => {
    await openMain(page, 'settings');
    const esi = page.locator('.card.setting', { has: page.locator('h3', { hasText: 'EVE API (ESI)' }) });
    await expect(esi.getByRole('button', { name: 'Войти через EVE' })).toBeEnabled();
    await expect(esi.locator('input.input.mono')).toHaveCount(0);
    await esi.getByRole('button', { name: /Дополнительно/ }).click();
    const id = esi.locator('input.input.mono');
    await expect(id).toHaveAttribute('placeholder', 'пусто — встроенный в сборку');
    await expect(esi.locator('.esi-char')).toHaveCount(2);
    await expect(esi.locator('.esi-char').first()).toContainText('Main Pilot');
  });

  test('EVE API без встроенного Client ID (?builtin=0)', async ({ page }) => {
    await openMain(page, 'settings', 'builtin=0');
    const esi = page.locator('.card.setting', { has: page.locator('h3', { hasText: 'EVE API (ESI)' }) });
    await expect(esi.locator('input.input.mono')).toBeVisible();
    await expect(esi.getByRole('button', { name: 'Войти через EVE' })).toBeDisabled();
    await expect(esi).toContainText('Сначала сохраните Client ID');
  });

  test('переключатель буфера обмена сохраняется', async ({ page }) => {
    await openMain(page, 'settings');
    const box = page.locator('label.toggle', { hasText: 'Читать трюм из буфера обмена' }).locator('input');
    await expect(box).toBeChecked();
    await page.locator('label.toggle', { hasText: 'Читать трюм из буфера обмена' }).click();
    await expect(box).not.toBeChecked();
    await page.reload();
    await expect(page.locator('label.toggle', { hasText: 'Читать трюм из буфера обмена' }).locator('input')).not.toBeChecked();
  });

  test('«Учёт»: начало учёта и оценка по истории сохраняются', async ({ page }) => {
    await openMain(page, 'settings');
    const card = page.getByTestId('acct-card');
    await expect(card.getByTestId('acct-from')).toHaveText('всё время');
    const est = card.locator('label.toggle input');
    await expect(est).not.toBeChecked(); // по умолчанию — только точный учёт
    await card.getByRole('button', { name: 'Считать с сегодня' }).click();
    await card.locator('label.toggle').click();
    await page.reload();
    await expect(page.getByTestId('acct-card').getByTestId('acct-from')).toHaveText(/^с \d\d\.\d\d$/);
    await expect(page.getByTestId('acct-card').locator('label.toggle input')).toBeChecked();
    // в «Статистике» — то же
    await page.locator('nav.side .nav', { hasText: 'Статистика' }).click();
    await expect(page.getByTestId('acct').getByTestId('acct-from')).toHaveText(/^с \d\d\.\d\d$/);
  });

  test('экспорт забегов в JSON скачивает файл', async ({ page }) => {
    await openMain(page, 'settings');
    const [dl] = await Promise.all([
      page.waitForEvent('download'),
      page.getByRole('button', { name: 'Экспорт забегов в JSON' }).click(),
    ]);
    expect(dl.suggestedFilename()).toMatch(/^abyss-runs-\d{4}-\d{2}-\d{2}\.json$/);
    const path = await dl.path();
    const fs = await import('node:fs/promises');
    const runs = JSON.parse(await fs.readFile(path, 'utf8'));
    expect(Array.isArray(runs)).toBe(true);
    expect(runs.length).toBeGreaterThan(10);
    expect(runs[0]).toHaveProperty('rooms');
    await expect(page.locator('.page-head .toast')).toContainText('Файл сохранён');
  });
});

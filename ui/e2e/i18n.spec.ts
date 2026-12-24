import { test, expect, openMain, openOverlay } from './fixtures';
import type { Page } from '@playwright/test';

// Мультиязычность: основные экраны на английском (?lang=en) — без кириллицы, кроме текстов ядра,
// помеченных data-raw (ошибки ESI как есть; data-raw-title — исходный текст ядра в подсказке) и названий
// языков в выборе языка (lang="ru", data-langname).

/** Кириллица в видимом тексте и подсказках (title/placeholder/aria-label). */
async function cyrillic(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const re = /[А-Яа-яЁё]/;
    const skip = (el: Element | null) => !!el?.closest('[data-raw], [data-langname], [lang]:not(html)');
    const bad: string[] = [];
    const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (w.nextNode()) {
      const n = w.currentNode;
      if (re.test(n.textContent ?? '') && !skip(n.parentElement)) bad.push(n.textContent!.trim());
    }
    document.querySelectorAll('[title], [placeholder], [aria-label]').forEach((el) => {
      for (const a of ['title', 'placeholder', 'aria-label']) {
        const v = el.getAttribute(a);
        if (v && re.test(v) && !skip(el) && !(a === 'title' && el.hasAttribute('data-raw-title'))) bad.push(`${a}=${v}`);
      }
    });
    return bad;
  });
}

async function noCyrillic(page: Page, where: string) {
  expect(await cyrillic(page), `кириллица на экране «${where}»`).toEqual([]);
}

test.describe('английский интерфейс (?lang=en)', () => {
  test('оверлей: все режимы без кириллицы', async ({ page }) => {
    for (const q of ['', 'mock=danger', 'mock=idle', 'mock=after', 'mock=start', 'mock=group', 'mock=multi', 'mock=nologs',
      'toast=run', 'toast=baseline', 'toast=no_before', 'ask=split', 'ask=party', 'esi=none', 'mock=after&share=on', 'mock=grpafter', 'mock=grpafter&grppart=1', 'mock=idle&gap=1']) {
      await openOverlay(page, `lang=en${q ? '&' + q : ''}`);
      await page.waitForTimeout(800); // уведомление о копии трюма, строка ESI
      await noCyrillic(page, `overlay ${q || 'run'}`);
    }
    // забег: прогноз, комната, мобы, меню филамента, разбивка «Сегодня»
    await openOverlay(page, 'lang=en');
    const run = page.locator('.ov-run');
    await expect(run.locator('.ov-timer-box .lbl')).toHaveText('until the abyss collapses');
    await expect(run.locator('.ov-margin')).toContainText(/on time|tight/);
    await expect(run.locator('.ov-margin')).toContainText('to spare');
    await expect(run.locator('.ov-room')).toContainText('Room 2/3');
    await expect(run.getByTestId('ov-room-t')).toContainText('longer than usual');
    await expect(run.locator('.th-line.k-neut')).toContainText('GJ');
    await expect(page.getByTestId('ov-foot')).toHaveText(/^Today: \d+ runs? · avg \d+:\d\d · [+−][\d.,]+[KMB] · [\d.,]+[KMB]\/h/);
    await run.locator('.ov-room').click();
    await expect(run.getByTestId('room-mobs').locator('.th-head')).toContainText('damage to us');
    await noCyrillic(page, 'overlay mobs');
    await page.locator('.ov-btn.fil').click();
    await expect(page.locator('.ov-menu-head')).toContainText('Burning now');
    await noCyrillic(page, 'overlay filament menu');
    await page.locator('.ov-btn.fil').click();
    await page.locator('.ov-isk').click();
    await expect(page.locator('.ov-tb .tb-head')).toContainText('Today');
    await noCyrillic(page, 'overlay today breakdown');
  });

  test('главное окно: «Now» без кириллицы', async ({ page }) => {
    for (const q of ['', 'mock=idle', 'esi=none', 'esi=expired', 'mock=nologs']) {
      await openMain(page, 'now', `lang=en${q ? '&' + q : ''}`);
      await noCyrillic(page, `now ${q}`);
    }
    await openMain(page, 'now', 'lang=en&mock=idle');
    await expect(page.locator('.content h1')).toHaveText('Now');
    await expect(page.locator('nav.side .nav').nth(1)).toContainText('Runs');
    const card = page.getByTestId('ready').filter({ hasText: 'Main Pilot' });
    await expect(card.getByTestId('chk-cargo')).toContainText('Cargo copied');
    await expect(card.getByTestId('chk-filament')).toContainText('4 pcs from cargo copy');
    const sup = card.getByTestId('chk-supply');
    await expect(sup.getByTestId('supply-warn').first()).toContainText('in cargo (+80 loaded) — may run short');
    await expect(sup.getByTestId('supply-diag')).toContainText(/over \d+ runs with copies before\/after \(fit [0-9A-F]{4}\)/);
    await sup.getByRole('button', { name: /all consumables/ }).click();
    await card.getByTestId('chk-fit').locator('button').click();
    await expect(card.locator('.fit-panel')).toContainText('High slots');
    await page.getByTestId('last-run').locator('.run-loot .link-btn').click();
    await page.locator('.isk-today .pop-trigger').click();
    await expect(page.locator('.isk-today .pop .tb')).toContainText('Dropped');
    await noCyrillic(page, 'now expanded');
    // Alt: группа статистики расхода — «any ship · T5» (подпись ядра переведена)
    await openMain(page, 'now', 'lang=en');
    await expect(page.getByTestId('ready').getByTestId('supply-diag')).toContainText('(any ship · T5)');
  });

  test('главное окно: «Runs» и «Statistics» без кириллицы', async ({ page }) => {
    await openMain(page, 'runs', 'lang=en');
    await expect(page.locator('.content h1')).toHaveText('Runs');
    const row = page.locator('.run-row').first();
    await row.click();
    const detail = page.locator('.run-detail');
    await expect(detail.locator('.rd-head')).toContainText('Spawn');
    await detail.locator('.rd-row').first().click();
    await expect(detail.locator('.rd-enemies .re-head')).toContainText('Does');
    await page.locator('.run-row').nth(1).locator('.chip.tier').click();
    await expect(page.locator('.run-tier-edit')).toContainText('Run filament');
    await noCyrillic(page, 'runs');

    await openMain(page, 'stats', 'lang=en');
    await expect(page.locator('.content h1')).toHaveText('Statistics');
    await expect(page.locator('.panel h2', { hasText: 'Profit by day' })).toBeVisible();
    await expect(page.getByTestId('use-stats').locator('h2')).toContainText('Used per run');
    await noCyrillic(page, 'stats');
    await page.getByTestId('acct').locator('label.toggle').click();
    await expect(page.locator('.panel h2', { hasText: 'Earned by day' })).toBeVisible();
    await page.locator('.profit-bar .seg button', { hasText: 'Cash' }).click();
    await expect(page.locator('.panel h2', { hasText: 'Cash by day' })).toBeVisible();
    await page.locator('.page-head .filters button', { hasText: /^T5$/ }).click();
    await expect(page.getByTestId('stats-iskh').locator('.kpi-label')).toHaveText('ISK per hour · T5');
    await page.locator('.fit-table .chip.tier').first().click();
    await noCyrillic(page, 'stats with estimate');
  });

  test('главное окно: «Systems» без кириллицы', async ({ page }) => {
    await openMain(page, 'systems', 'lang=en');
    await expect(page.locator('.content h1')).toHaveText('Systems');
    await expect(page.getByTestId('sys-pick-base')).toContainText('Pick a base');
    await noCyrillic(page, 'systems no base');
    await page.getByTestId('sys-base-input').fill('dodi');
    await page.getByTestId('sys-hit').first().click();
    await expect(page.getByTestId('sys-row').first()).toBeVisible();
    await expect(page.getByTestId('sys-coverage')).toContainText('History: 24 h of 24');
    await page.locator('[data-testid="sys-row"][data-name="Botane"]').click();
    await expect(page.getByTestId('sys-hours')).toContainText('Quiet hours');
    await noCyrillic(page, 'systems table');
    // «Route in game»: вопрос про право, итог
    await page.locator('[data-testid="sys-row"][data-name="Dodixie"]').getByTestId('sys-route').click();
    await expect(page.getByTestId('sys-route-msg')).toContainText('This needs a separate EVE permission');
    await noCyrillic(page, 'systems route ask');
    await page.getByTestId('sys-route-allow').click();
    await expect(page.getByTestId('sys-route-msg')).toContainText('Route to Dodixie sent to the EVE client of Main Pilot');
    await expect(page.getByTestId('sys-route-detail')).toHaveText('Route in game');
    await noCyrillic(page, 'systems route done');
    await openMain(page, 'systems', 'lang=en&sys=none');
    await page.getByTestId('sys-base-input').fill('Botane');
    await page.getByTestId('sys-hit').first().click();
    await expect(page.getByTestId('sys-no-history')).toContainText('No history yet');
    await noCyrillic(page, 'systems no history');
  });

  test('главное окно: «Settings» без кириллицы', async ({ page }) => {
    await openMain(page, 'settings', 'lang=en');
    await expect(page.locator('.content h1')).toHaveText('Settings');
    const esi = page.locator('.card.setting', { has: page.locator('h3', { hasText: 'EVE API (ESI)' }) });
    await esi.getByRole('button', { name: /Advanced/ }).click();
    await esi.getByRole('button', { name: /How to get a Client ID/ }).click();
    await expect(esi.locator('input.input.mono')).toHaveAttribute('placeholder', 'empty — built into this release');
    await expect(page.getByTestId('sound-card')).toContainText('10 minutes left');
    await expect(page.getByTestId('appearance')).toContainText('logs from the English and Russian EVE clients');
    await noCyrillic(page, 'settings');
    // обмен результатами включён: раздел, «что хранится», «Поддержать ISK»
    await openMain(page, 'settings', 'lang=en&share=on');
    await page.getByTestId('share-me').click();
    await expect(page.getByTestId('share-me-view')).toBeVisible();
    await page.getByTestId('donate-settings').click();
    await expect(page.getByTestId('donate-panel')).toContainText('send a transfer to');
    await noCyrillic(page, 'settings sharing');
    await openMain(page, 'runs', 'lang=en&share=on');
    await page.locator('.run-row', { has: page.locator('[data-status="error"]') }).first().click();
    await expect(page.getByTestId('share-box')).toContainText('error');
    await noCyrillic(page, 'runs sharing');
    await page.getByTestId('share-box').getByTestId('share-run').click();
    await expect(page.getByTestId('share-dialog')).toContainText('What will be sent');
    await noCyrillic(page, 'runs share dialog');
    await page.getByTestId('share-cancel').click();
    // подключение из настроек: текст «что произойдёт»
    await page.evaluate(() => localStorage.clear());
    await openMain(page, 'settings', 'lang=en');
    await page.getByTestId('share-mode-ask').click();
    await expect(page.getByTestId('share-connect-box')).toContainText('is sent to abyss-helper.example once');
    await noCyrillic(page, 'settings share connect');
    await openMain(page, 'settings', 'lang=en&builtin=0&esi=expired');
    await expect(page.locator('.esi-err').first()).toContainText('login expired');
    await noCyrillic(page, 'settings expired');
  });
});

test.describe('выбор языка', () => {
  test('переключатель в «Настройках»: сразу, без перезагрузки, и сохраняется', async ({ page }) => {
    await openMain(page, 'settings');
    await expect(page.locator('.content h1')).toHaveText('Настройки');
    const sel = page.getByTestId('lang-select');
    await expect(sel).toHaveValue('auto');
    await expect(sel.locator('option[value="auto"]')).toHaveText('Авто — язык системы (Русский)');
    await sel.selectOption('en');
    await expect(page.locator('.content h1')).toHaveText('Settings');
    await expect(page.locator('nav.side .nav').first()).toContainText('Now');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await noCyrillic(page, 'settings after switch');
    await page.reload();
    await expect(page.locator('.content h1')).toHaveText('Settings');
    // машинный перевод помечен
    await page.getByTestId('lang-select').selectOption('de');
    await expect(page.getByTestId('lang-machine')).toBeVisible();
    await page.getByTestId('lang-select').selectOption('ru');
    await expect(page.locator('.content h1')).toHaveText('Настройки');
    await expect(page.getByTestId('lang-machine')).toHaveCount(0);
  });

  test('все языки: вкладки открываются без ошибок и без английских заглушек ключей', async ({ page }) => {
    const langs = await (async () => {
      await openMain(page, 'settings');
      return page.getByTestId('lang-select').locator('option:not([value="auto"])').evaluateAll((o) => o.map((x) => (x as HTMLOptionElement).value));
    })();
    expect(langs).toEqual(expect.arrayContaining(['en', 'ru', 'de', 'fr', 'es', 'ja', 'ko', 'zh']));
    for (const l of langs) {
      for (const tab of ['now', 'runs', 'stats', 'systems', 'multibox', 'settings'] as const) {
        await openMain(page, tab, `lang=${l}&mock=idle`);
        await expect(page.locator('.loading')).toHaveCount(0);
        // ключ без перевода показался бы как «nav.now» / «stats.h_fits»
        const raw = await page.locator('.content').evaluate((el) => (el as HTMLElement).innerText.match(/\b[a-z]+\.[a-z_]+(\.[a-z_]+)*\b/g) ?? []);
        expect(raw.filter((x) => /^(common|nav|now|runs|stats|set|snd|esi|esic|loot|tb|ov|fit|th|sup|chart|acct|bd|src|rust|tier|weather|kind|status|verdict|room|day|ago|mb|sys)\./.test(x)), `${l}/${tab}`).toEqual([]);
      }
      await openOverlay(page, `lang=${l}`);
      await expect(page.locator('.ov-run')).toBeVisible();
    }
  });
});

for (const [locale, lang, now] of [['en-US', 'en', 'Now'], ['de-DE', 'de', 'Jetzt'], ['ja-JP', 'ja', '現在'], ['pt-BR', 'en', 'Now']] as const) {
  test.describe(`язык системы ${locale}`, () => {
    test.use({ locale });
    test(`«Авто» → ${lang}`, async ({ page }) => {
      await openMain(page, 'now');
      await expect(page.locator('html')).toHaveAttribute('lang', new RegExp(`^${lang}`));
      await expect(page.locator('.content h1')).toHaveText(now);
    });
  });
}

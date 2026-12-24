import { test, expect, openOverlay, openMain } from './fixtures';
import type { Page } from '@playwright/test';

// 0.6.5: групповой забег своими окнами в оверлее — сводная строка группы над окнами, у окон «подобрал сам»;
// подпись итога дня с составом лута (копии трюма + ESI). Данные — ?mock=grpafter (src/mock.ts).

/** Ничего не вылезает за карточку оверлея по ширине. */
async function noOverflow(page: Page) {
  const bad = await page.evaluate(() => {
    return [...document.querySelectorAll('.ov-card *')].filter((el) => {
      const r = el.getBoundingClientRect();
      // не шире своего блока: рамки группы или карточки
      const box = (el.parentElement!.closest('.ov-gafter') ?? el.closest('.ov-card'))!.getBoundingClientRect();
      return r.width > 0 && (r.right > box.right + 0.5 || el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).overflow === 'hidden' && !el.matches('.nm, .ov-room-txt, .tb-item .nm'));
    }).map((el) => el.className + ': ' + (el.textContent ?? '').slice(0, 40));
  });
  expect(bad, 'обрезано/вылезает').toEqual([]);
}

const SHOTS = process.env.OV_SHOTS; // путь к docs/screenshots — сохранить скриншоты

async function shot(page: Page, name: string) {
  if (SHOTS) await page.locator('.ov-card').screenshot({ path: `${SHOTS}/overlay-group-${name}.png` });
}

test.describe('оверлей: группа своих окон после забега', () => {
  test('группа из трёх: сводная строка с общим лутом и «на пилота», у окон «подобрал сам»', async ({ page }) => {
    await openOverlay(page, 'mock=grpafter');
    const box = page.getByTestId('ov-gafter');
    await expect(box).toHaveCount(1);
    const sum = box.getByTestId('ov-gsum');
    await expect(sum).toContainText('3×');
    await expect(sum.getByTestId('ov-gsum-loot')).toHaveText('+97,7 млн');
    await expect(sum).toContainText('Лут группы +97,7 млн · итог +96,8 млн');
    await expect(sum.getByTestId('ov-gsum-per')).toHaveText('+32,3 млн');
    await expect(sum).toContainText('на пилота +32,3 млн (1/3)');
    await expect(sum.getByTestId('ov-gsum-part')).toHaveCount(0);
    expect(await sum.getAttribute('title')).toContain('Лут группы 97,7 млн − филаменты 950 − расходники 941 тыс. = итог +96,8 млн');
    // окна: «подобрал сам», а не «Лут … итог» — не читается как доля
    const rows = box.getByTestId('ov-after');
    await expect(rows).toHaveCount(3);
    await expect(rows.nth(0)).toContainText('доля +32,3 млн · сам +403 тыс.');
    await expect(rows.nth(0)).toContainText('трюм запомнен');
    await expect(rows.nth(2)).toContainText('доля +32,3 млн · сам +96,9 млн');
    await expect(box).not.toContainText('итог +102');
    await expect(box.locator('.ov-after').first()).not.toContainText('расходники');
    expect(await rows.nth(0).getAttribute('title')).toMatch(/не доля группы[\s\S]*Лут \+403 тыс\. · филамент — · расходники −302 тыс\. · итог \+101 тыс\./);
    // «трюм запомнен» — в строке окна, отдельной строки-подсказки нет
    await expect(box.locator('.ov-hint.ok')).toHaveCount(0);
    // подпись дня: две части лута
    const cap = page.getByTestId('ov-cap');
    await expect(cap).toHaveText('лут 112,8 млн: 97,7 млн по копиям трюма + 15,1 млн по данным ESI − филаменты 31 тыс. − расходники 941 тыс.');
    await expect(cap).not.toContainText('ждёт ESI');
    expect(await cap.getAttribute('title')).toContain('ESI ещё не подтвердил');
    await noOverflow(page);
    await shot(page, 'after');
    // разбивка «Сегодня»: источник у частей и у предметов
    await page.locator('.ov-isk').click();
    const tb = page.locator('.ov-tb');
    await expect(tb.getByTestId('tb-part-clip')).toContainText('97,7 млн');
    await expect(tb.getByTestId('tb-part-esi')).toContainText('15,1 млн');
    await expect(tb.locator('.tb-item', { hasText: 'Gravid' }).getByTestId('tb-src-esi')).toHaveText(' · ESI');
    await expect(tb.locator('.tb-item', { hasText: 'Triglavian' })).toContainText('трюм');
    await shot(page, 'today');
  });

  test('лут учтён не по всем окнам: «по 2 из 3 окон», у окна без копии — ждём копию', async ({ page }) => {
    await openOverlay(page, 'mock=grpafter&grppart=1');
    const sum = page.getByTestId('ov-gsum');
    await expect(sum.getByTestId('ov-gsum-part')).toHaveText('по 2 из 3 окон');
    expect(await sum.getAttribute('title')).toContain('Лут учтён по 2 из 3 окон: у Alt Pilot — нет копии трюма');
    await expect(page.getByTestId('ov-after').nth(1)).toContainText('свой лут неизвестен');
    await expect(page.getByTestId('ov-after').nth(1)).toContainText('ждём копию трюма');
    await noOverflow(page);
    await shot(page, 'partial');
  });

  test('«у каждого свой»: только общий итог, без «на пилота»', async ({ page }) => {
    await openOverlay(page, 'mock=grpafter&grpown=1');
    const sum = page.getByTestId('ov-gsum');
    await expect(sum).toContainText('Лут группы +97,7 млн · итог +96,8 млн');
    await expect(sum.getByTestId('ov-gsum-per')).toHaveCount(0);
    await expect(sum.locator('.ov-gsum-l')).toHaveCount(1);
  });

  test('минимальная ширина: длинные имена и миллиарды не обрезаются', async ({ page }) => {
    await openOverlay(page, 'mock=grpafter&grplong=1&grppart=1');
    await page.addStyleTag({ content: '.ov-card { width: 320px !important; }' });
    await expect(page.getByTestId('ov-gsum-loot')).toHaveText('+1,22 млрд');
    await noOverflow(page);
    // сводная строка — две строки текста; шрифт системы шире (Linux в GitHub Actions) — допустим один перенос
    const h = await page.getByTestId('ov-gsum').evaluate((el) => el.getBoundingClientRect().height);
    expect(h).toBeLessThan(60);
    await shot(page, 'narrow');
  });

  test('одиночный забег — как раньше (без сводной строки)', async ({ page }) => {
    await openOverlay(page, 'mock=idle');
    await expect(page.getByTestId('ov-gsum')).toHaveCount(0);
    await expect(page.getByTestId('ov-after')).toContainText(/Лут \+.+ · филамент −.+ · итог [+−]/);
    await shot(page, 'solo');
  });

  test('скрытое окно группы: сводная строка остаётся, строки окна нет', async ({ page }) => {
    await openOverlay(page, 'mock=grpafter');
    await page.getByTestId('ov-hide').nth(1).click({ force: true });
    await expect(page.getByTestId('ov-after')).toHaveCount(2);
    await expect(page.getByTestId('ov-gsum')).toContainText('+97,7 млн');
  });

  test('вкладка «Сейчас»: та же подпись дня с двумя частями', async ({ page }) => {
    await openMain(page, 'now', 'mock=grpafter');
    await expect(page.getByTestId('now-day-cap')).toContainText('лут 112,8 млн: 97,7 млн по копиям трюма + 15,1 млн по данным ESI');
  });
});

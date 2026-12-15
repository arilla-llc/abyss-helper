import { test, expect, openMain } from './fixtures';
import type { Page } from '@playwright/test';

// «Забеги»: групповой забег своих окон — одна строка на группу (мок: Main + Alt + Third, у Third нет данных о луте:
// ни копии трюма, ни ESI; лут делят на троих).

const group3 = (page: Page) => page.locator('.run-row.grp[data-group="3"]');
const mockShare = (page: Page) => page.evaluate(() => JSON.parse(localStorage.getItem('mock-share') ?? '{}'));

test.describe('«Забеги»: группа своих окон', () => {
  test('группа из трёх — одна строка; раскрытие: три участника, комнаты один раз, доля у окна без данных', async ({ page }) => {
    await openMain(page, 'runs');
    await expect(page.locator('.run-row').first()).toBeVisible();
    // одна строка на группу: «3 корабля», корабль «Gila ×3», короткие имена; строк Third Pilot отдельно нет
    await expect(group3(page)).toHaveCount(1);
    const row = group3(page);
    await expect(row.getByTestId('grp-ships')).toHaveText('3 корабля');
    await expect(row.locator('.grp-ship')).toHaveText(' · Gila ×3');
    await expect(row.getByTestId('grp-names')).toHaveText('Main · Alt · Third');
    await expect(row.locator('.char')).toHaveAttribute('title', /Main Pilot.*Alt Pilot.*Third Pilot/);
    await expect(page.locator('.run-row:not(.grp) .char', { hasText: 'Third Pilot' })).toHaveCount(0);
    // счётчик вверху и по дню — группа считается одним забегом
    const rows = await page.locator('.run-row').count();
    await expect(page.locator('.page-head')).toContainText(`${rows} забег`);
    // лут: общий итог, «2/3» (учтено 2 окна из 3), мелко — на пилота
    await expect(row.getByTestId('grp-part-mark')).toHaveText('2/3');
    await expect(row.getByTestId('grp-per-pilot')).toContainText('на пилота');
    await expect(row.getByTestId('share-row')).toHaveCount(1);

    await row.locator('.t').click();
    const d = page.getByTestId('grp-detail');
    await expect(d).toBeVisible();
    await expect(d.locator('.rd-row')).toHaveCount(3); // комнаты — один раз
    const members = d.getByTestId('grp-member');
    await expect(members).toHaveCount(3);
    await expect(members.locator('.gm-name')).toHaveText(['Main Pilot', 'Alt Pilot', 'Third Pilot']);
    // у окна без своих данных доля — та же треть, не прочерк
    const loots = await members.getByTestId('member-loot').allTextContents();
    expect(loots.every((x) => x.replace('!', '') === loots[0])).toBe(true);
    expect(loots[2]).toMatch(/^1\/3\+[\d,]+ млн!$/);
    await expect(members.nth(2).getByTestId('member-nodata')).toHaveAttribute('title', 'нет копии трюма, ESI не подключён');
    // одна честная строка о неполном итоге; «Делили лут · флот» нет — флот из своих окон
    await expect(d.getByTestId('grp-partial')).toHaveText('!Лут учтён по 2 из 3 окон: у Third Pilot — нет копии трюма, ESI не подключён — общий итог неполный');
    await expect(d.getByTestId('grp-each')).toContainText('Доля каждого (1/3):');
    await expect(d.locator('.rd-share')).toHaveCount(0);
    await expect(d).not.toContainText('похоже на группу');
    // детали окна — по клику на участника, по одному
    await members.nth(2).click();
    await expect(d.getByTestId('grp-member-detail')).toHaveCount(1);
    await expect(d.getByTestId('grp-member-detail')).toContainText('Лут: нет данных — нет копии трюма, ESI не подключён');
    await members.nth(1).click();
    await expect(d.getByTestId('grp-member-detail')).toHaveCount(1);
    await expect(d.getByTestId('grp-member-detail').locator('.loot-items')).toBeVisible();

    // «У каждого свой»: у окна без данных — «нет данных» с причиной, доли на пилота нет
    await d.locator('.rd-group .seg button', { hasText: 'У каждого свой' }).click();
    await expect(members.nth(2).getByTestId('member-loot')).toHaveText('нет данных');
    await expect(members.nth(2).getByTestId('member-loot')).toHaveAttribute('title', 'нет копии трюма, ESI не подключён');
    await expect(row.getByTestId('grp-per-pilot')).toHaveCount(0);
    await expect(d.getByTestId('grp-partial')).toBeVisible();
    await d.locator('.rd-group .seg button', { hasText: 'Делить на 3' }).click();
    await expect(row.getByTestId('grp-per-pilot')).toBeVisible();
  });

  test('фильтр по персонажу находит группу по любому участнику', async ({ page }) => {
    await openMain(page, 'runs');
    await page.locator('.page-head .seg button', { hasText: 'Third Pilot' }).click();
    await expect(page.locator('.run-row')).toHaveCount(1);
    await expect(group3(page)).toHaveCount(1);
    await expect(page.locator('.page-head')).toContainText('забег'); // счётчик истории — по строкам, не по окнам
  });

  test('кто-то потерял корабль — видно в строке группы (?grplost=1)', async ({ page }) => {
    await openMain(page, 'runs', 'grplost=1');
    const row = group3(page);
    await expect(row.locator('.chip.status')).toHaveText('Пройден');
    await expect(row.getByTestId('grp-st-extra')).toHaveText('1 потерян');
  });

  test('обмен: одна кнопка на группу, отправляются все окна; «отправлено 2 из 3»', async ({ page }) => {
    await openMain(page, 'runs', 'share=on');
    const row = group3(page);
    await row.getByTestId('share-row').click();
    const dlg = page.getByTestId('share-dialog');
    await expect(dlg.getByTestId('share-dialog-group')).toContainText('уйдёт 3 пакета');
    await expect(dlg.getByTestId('share-dialog-member')).toHaveText(['Main Pilot', 'Alt Pilot', 'Third Pilot']);
    await expect(dlg.getByTestId('share-preview-group')).toBeVisible();
    await dlg.getByTestId('share-dialog-member').nth(2).click();
    await expect(dlg.getByTestId('share-dialog-member').nth(2)).toHaveClass(/on/);
    await dlg.getByTestId('share-send').click();
    await expect(dlg).toHaveCount(0);
    await expect(row.getByTestId('share-st')).toHaveAttribute('data-status', 'sent', { timeout: 4000 });
    // одно из окон не отправлено → «отправлено 2 из 3»
    const st = await mockShare(page);
    const queuedLast = Object.keys(st.sent_blocks).slice(-3);
    expect(queuedLast).toHaveLength(3);
    await page.evaluate((id) => {
      const s = JSON.parse(localStorage.getItem('mock-share')!);
      delete s.statuses[id];
      localStorage.setItem('mock-share', JSON.stringify(s));
    }, queuedLast[2]);
    await page.reload();
    await expect(row.getByTestId('share-st')).toHaveAttribute('data-status', 'partial');
    await expect(row.getByTestId('share-st')).toHaveText('↑2/3');
    await row.locator('.t').click();
    await expect(page.getByTestId('grp-share-state')).toHaveText('отправлено 2 из 3');
  });

  test('английский интерфейс: группа без кириллицы', async ({ page }) => {
    await openMain(page, 'runs', 'lang=en');
    const row = group3(page);
    await expect(row.getByTestId('grp-ships')).toHaveText('3 ships');
    await row.locator('.t').click();
    const d = page.getByTestId('grp-detail');
    await expect(d.getByTestId('grp-partial')).toContainText('Loot counted for 2 of 3 windows: Third Pilot — no cargo copy, ESI not connected');
    await d.getByTestId('grp-member').nth(0).click();
    const text = (await row.textContent()) + (await d.textContent());
    expect(text).not.toMatch(/[А-Яа-яЁё]/);
  });
});

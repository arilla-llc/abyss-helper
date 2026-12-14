import { test, expect, openMain } from './fixtures';
import type { Page } from '@playwright/test';

// Мультибокс (0.4.0): раздел в главном окне и HTML-слой подписей окна-миниатюры (мок: три Нергала + окно входа).
// Реальные DWM-миниатюры и переключение окон (Win32) здесь не проверить — только интерфейс.

const ALT = `mbthumb-${(0x1a2b02).toString(16)}`;
const MAIN = `mbthumb-${(0x1a2b01).toString(16)}`;
const THIRD = `mbthumb-${(0x1a2b03).toString(16)}`;
const LOGIN = `mbthumb-${(0x1a2b04).toString(16)}`;

async function openThumb(page: Page, label: string, q = 'mb=on') {
  await page.goto('about:blank'); // меняется только якорь — иначе страница не перезагрузится (мок с нуля)
  await page.goto(`?${q}#/thumb?label=${label}`);
  await expect(page.getByTestId('thumb')).toBeVisible();
}

const switches = (page: Page) => page.evaluate(() => (window as unknown as { __mbSwitches?: number[] }).__mbSwitches ?? []);

test.describe('Мультибокс: раздел в главном окне', () => {
  test('правило, окна, миниатюры вкл/выкл, «Перейти», порядок', async ({ page }) => {
    await openMain(page, 'multibox');
    await expect(page.locator('.content h1')).toHaveText('Мультибокс');
    await expect(page.locator('nav.side .nav.active')).toContainText('Мультибокс');
    await expect(page.getByTestId('mb-rule')).toContainText('никогда не отправляет в клиенты EVE нажатия клавиш, клики и движение мыши');
    const rows = page.getByTestId('mb-row');
    await expect(rows).toHaveCount(4);
    await expect(rows.nth(0)).toHaveAttribute('data-name', 'Alt Pilot'); // по алфавиту, пока порядок не задан
    await expect(rows.nth(3)).toContainText('Экран входа');
    const main = page.locator('[data-testid="mb-row"][data-name="Main Pilot"]');
    const third = page.locator('[data-testid="mb-row"][data-name="Third Pilot"]');
    await expect(main.getByTestId('mb-active')).toBeVisible();
    await expect(main).toContainText('логи найдены');
    await expect(third).toContainText('логов нет — только имя');
    await expect(third).toContainText('свёрнуто');
    await expect(page.locator('[data-testid="mb-row"][data-name="Alt Pilot"]')).toContainText('бьют');
    await expect(main).toContainText('⌖ Ephialtes Lancer');

    // включить миниатюры, скрыть миниатюру Third
    await expect(main).not.toContainText('миниатюра');
    await page.getByTestId('mb-opt-enabled').locator('..').click();
    await expect(main).toContainText('миниатюра');
    await third.getByTestId('mb-show').locator('..').click();
    await expect(third.getByTestId('mb-show')).not.toBeChecked();
    await expect(third).not.toContainText('миниатюра');

    // 0.5.1: окно экрана входа по умолчанию без миниатюры; опция «Показывать окна экрана входа» включает
    const login = rows.nth(3);
    await expect(login.getByTestId('mb-login-nothumb')).toContainText('без миниатюры, пока персонаж не загрузится');
    await expect(login.locator('.mb-chip.on')).toHaveCount(0);
    await expect(page.getByTestId('mb-opt-show_login')).not.toBeChecked();
    await page.getByTestId('mb-opt-show_login').locator('..').click();
    await expect(login.getByTestId('mb-login-nothumb')).toHaveCount(0);
    await expect(login.locator('.mb-chip.on')).toBeVisible();
    await page.getByTestId('mb-opt-show_login').locator('..').click();
    await expect(login.locator('.mb-chip.on')).toHaveCount(0);

    // «Перейти» — одно переключение на Alt
    await page.locator('[data-testid="mb-row"][data-name="Alt Pilot"]').getByTestId('mb-go').click();
    expect(await switches(page)).toEqual([0x1a2b02]);
    await expect(page.locator('[data-testid="mb-row"][data-name="Alt Pilot"]').getByTestId('mb-active')).toBeVisible();

    // порядок круга: Main вверх
    await main.getByRole('button', { name: 'Выше' }).click();
    await expect(rows.nth(0)).toHaveAttribute('data-name', 'Main Pilot');
    await expect(rows.nth(1)).toHaveAttribute('data-name', 'Alt Pilot');

    // опции и непрозрачность сохраняются
    await page.getByTestId('mb-opt-locked').locator('..').click();
    await page.getByTestId('mb-opt-hide_inactive').locator('..').click();
    await page.getByTestId('mb-opacity').fill('0.6');
    await page.getByTestId('mb-reset').click();
    await expect(page.locator('.page-head .toast')).toContainText('Расположение сброшено');

    await page.reload();
    await expect(page.getByTestId('mb-row').nth(0)).toHaveAttribute('data-name', 'Main Pilot');
    await expect(page.getByTestId('mb-opt-enabled')).toBeChecked();
    await expect(page.getByTestId('mb-opt-locked')).toBeChecked();
    await expect(page.getByTestId('mb-opt-hide_inactive')).not.toBeChecked();
    await expect(page.getByTestId('mb-opt-hide_active')).not.toBeChecked();
    await expect(page.locator('[data-testid="mb-row"][data-name="Third Pilot"]').getByTestId('mb-show')).not.toBeChecked();
    const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings') ?? '{}').multibox);
    expect(saved).toMatchObject({ enabled: true, locked: true, hide_inactive: false, opacity: 0.6, order: ['Main Pilot', 'Alt Pilot', 'Third Pilot'] });
    expect(saved.chars).toEqual([{ name: 'Third Pilot', show: false, hotkey: null }]);
  });

  test('горячие клавиши: запись, зарезервированные, повтор, очистка, занятая другой программой', async ({ page }) => {
    await openMain(page, 'multibox');
    const alt = page.locator('[data-testid="mb-row"][data-name="Alt Pilot"]');
    await alt.getByTestId('mb-hk-char').click();
    await expect(alt.getByTestId('mb-hk-char')).toHaveText('Нажмите сочетание…');
    await page.keyboard.down('Control'); // только модификатор — ждём клавишу
    await expect(alt.getByTestId('mb-hk-char')).toHaveText('Нажмите сочетание…');
    await page.keyboard.up('Control');
    await page.keyboard.press('Control+Shift+Digit2');
    await expect(alt.getByTestId('mb-hk-char')).toHaveText('Ctrl+Shift+2');

    // Ctrl+Shift+A — оверлея
    const next = page.getByTestId('mb-hk-next');
    await next.click();
    await page.keyboard.press('Control+Shift+KeyA');
    await expect(page.getByTestId('mb-hk-next-err')).toContainText('занята оверлеем');
    await expect(next).toHaveText('не задана');
    // уже назначено Alt
    await next.click();
    await page.keyboard.press('Control+Shift+Digit2');
    await expect(page.getByTestId('mb-hk-next-err')).toContainText('уже назначена');
    await next.click();
    await page.keyboard.press('F1');
    await expect(next).toHaveText('F1');
    // Esc — отмена записи
    await page.getByTestId('mb-hk-prev').click();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('mb-hk-prev')).toHaveText('не задана');
    // F12 в демо «занята другой программой» — ошибка из Rust
    await page.getByTestId('mb-hk-hit').click();
    await page.keyboard.press('F12');
    await expect(page.getByTestId('mb-hk-errors')).toContainText('F12: занята другой программой');

    const mbs = await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings') ?? '{}').multibox);
    expect(mbs).toMatchObject({ hotkey_next: 'F1', hotkey_prev: null, hotkey_hit: 'F12' });
    expect(mbs.chars).toEqual([{ name: 'Alt Pilot', show: true, hotkey: 'ctrl+shift+Digit2' }]);

    // очистка: Backspace при записи и кнопка «×»
    await alt.getByTestId('mb-hk-char').click();
    await page.keyboard.press('Backspace');
    await expect(alt.getByTestId('mb-hk-char')).toHaveText('не задана');
    await page.getByTestId('mb-hotkeys').getByRole('button', { name: 'Очистить' }).last().click();
    await expect(page.getByTestId('mb-hk-errors')).toHaveCount(0);
  });

  test('порядок: подпись, номера в списке и на миниатюрах меняются сразу', async ({ page }) => {
    await openMain(page, 'multibox', 'mb=on');
    await expect(page.getByTestId('mb-order-note')).toContainText('Порядок — для переключения по кругу (клавиши «следующее / предыдущее») и расстановки миниатюр');
    const rows = page.getByTestId('mb-row');
    await expect(rows.nth(0).getByTestId('mb-ord')).toHaveText('1');
    await expect(rows.nth(0)).toHaveAttribute('data-name', 'Alt Pilot');
    await expect(rows.nth(3).getByTestId('mb-ord')).toHaveCount(0); // экран входа — вне круга
    await openThumb(page, ALT);
    await expect(page.getByTestId('mt-ord')).toHaveText('1');
    // Third — в начало: два шага вверх
    await openMain(page, 'multibox', 'mb=on');
    const third = page.locator('[data-testid="mb-row"][data-name="Third Pilot"]');
    await third.getByRole('button', { name: 'Выше' }).click();
    await third.getByRole('button', { name: 'Выше' }).click();
    await expect(rows.nth(0)).toHaveAttribute('data-name', 'Third Pilot');
    await expect(third.getByTestId('mb-ord')).toHaveText('1');
    await expect(page.locator('[data-testid="mb-row"][data-name="Alt Pilot"]').getByTestId('mb-ord')).toHaveText('2');
    for (const [label, n] of [[THIRD, '1'], [ALT, '2'], [MAIN, '3']] as const) {
      await openThumb(page, label);
      await expect(page.getByTestId('mt-ord')).toHaveText(n);
    }
    await openThumb(page, LOGIN, 'mb=on&mblogin=1');
    await expect(page.getByTestId('mt-ord')).toHaveCount(0);
  });

  test('не Windows — «работает только в Windows»', async ({ page }) => {
    await openMain(page, 'multibox', 'mb=unsupported');
    await expect(page.getByTestId('mb-unsupported')).toContainText('только в Windows');
    await expect(page.getByTestId('mb-row')).toHaveCount(0);
    await expect(page.getByTestId('mb-reset')).toBeDisabled();
  });
});

test.describe('Мультибокс: подписи миниатюры', () => {
  test('бьют и скрамят, «другая цель», секунды по цели, урон', async ({ page }) => {
    await openThumb(page, ALT);
    const th = page.getByTestId('thumb');
    await expect(page.getByTestId('mt-name')).toHaveText('Alt Pilot');
    await expect(th).toHaveClass(/\balert\b/);
    await expect(th).not.toHaveClass(/\bactive\b/);
    await expect(page.getByTestId('mt-scram')).toHaveText('скрам');
    await expect(page.getByTestId('mt-in')).toHaveText('−140/с');
    await expect(page.getByTestId('mt-dps')).toHaveText('640/с');
    await expect(page.getByTestId('mt-target')).toHaveText('⌖ Ephialtes Entangler');
    await expect(page.getByTestId('mt-sec')).toHaveText(/^\d+ с$/);
    const s1 = Number((await page.getByTestId('mt-sec').innerText()).split(' ')[0]);
    await expect.poll(async () => Number((await page.getByTestId('mt-sec').innerText()).split(' ')[0])).toBeGreaterThan(s1);
    await expect(page.getByTestId('mt-other')).toHaveText('другая цель');
    // область миниатюры сообщена в Rust (физ. px, без полос подписей)
    const slot = await page.evaluate(() => (window as unknown as { __mbSlot?: { x: number; y: number; w: number; h: number } }).__mbSlot);
    expect(slot && slot.w > 200 && slot.h > 100 && slot.y >= 18).toBeTruthy();
  });

  test('активное окно, только имя без логов, экран входа', async ({ page }) => {
    await openThumb(page, MAIN);
    await expect(page.getByTestId('thumb')).toHaveClass(/\bactive\b/);
    await expect(page.getByTestId('thumb')).not.toHaveClass(/\balert\b/);
    await expect(page.getByTestId('mt-target')).toHaveText('⌖ Ephialtes Lancer');
    await expect(page.getByTestId('mt-other')).toHaveCount(0);
    await expect(page.getByTestId('mt-in')).toHaveCount(0);

    await openThumb(page, THIRD);
    await expect(page.getByTestId('mt-name')).toHaveText('Third Pilot');
    await expect(page.getByTestId('mt-bot')).toHaveText('');
    await expect(page.getByTestId('mt-dps')).toHaveCount(0);
    await expect(page.getByTestId('mt-slot')).toContainText('свёрнуто');

    await openThumb(page, LOGIN, 'mb=on&mblogin=1');
    await expect(page.getByTestId('mt-name')).toHaveText('Экран входа');
  });

  test('клик — одно переключение; перетаскивание — без переключения; закреплено — без уголка', async ({ page }) => {
    await openThumb(page, ALT);
    const box = (await page.getByTestId('mt-slot').boundingBox())!;
    await page.mouse.click(box.x + 40, box.y + 40);
    await expect.poll(() => switches(page)).toEqual([0x1a2b02]);
    // уже активно — повторный клик ничего не делает
    await page.mouse.click(box.x + 40, box.y + 40);
    await page.waitForTimeout(200);
    expect(await switches(page)).toEqual([0x1a2b02]);
    // перетаскивание не переключает (страница заново — активно снова Main)
    await openThumb(page, ALT);
    await page.mouse.move(box.x + 40, box.y + 40);
    await page.mouse.down();
    await page.mouse.move(box.x + 90, box.y + 60, { steps: 4 });
    await page.mouse.up();
    await page.waitForTimeout(200);
    expect(await switches(page)).toEqual([]);
    await expect(page.getByTestId('mt-grip')).toBeVisible();

    await page.evaluate(() => localStorage.setItem('mock-settings', JSON.stringify({ multibox: { enabled: true, locked: true, labels: false } })));
    await openThumb(page, ALT, '');
    await expect(page.getByTestId('mt-grip')).toHaveCount(0);
    await expect(page.getByTestId('thumb')).toHaveClass(/\bbare\b/);
    await expect(page.getByTestId('mt-name')).toHaveCount(0);
    await expect(page.getByTestId('thumb')).not.toHaveClass(/\balert\b/); // подписи выключены — и рамка тоже
  });

  test('английский интерфейс: без кириллицы', async ({ page }) => {
    await openMain(page, 'multibox', 'lang=en');
    await expect(page.locator('.content h1')).toHaveText('Multibox');
    await expect(page.getByTestId('mb-rule')).toContainText('never sends keys, clicks or mouse movement to EVE clients');
    await expect(page.getByTestId('mb-order-note')).toContainText('Order — for cycling between windows');
    await openThumb(page, ALT, 'mb=on&lang=en');
    await expect(page.getByTestId('mt-other')).toHaveText('other target');
    await expect(page.getByTestId('mt-sec')).toHaveText(/^\d+ s$/);
    const cyr = await page.evaluate(() => /[А-Яа-яЁё]/.test(document.body.innerText));
    expect(cyr).toBe(false);
  });
});

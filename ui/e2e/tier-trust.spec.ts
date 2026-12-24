import { test, expect, openMain } from './fixtures';

// Достоверность тира (0.6.1): тир по сожжённому филаменту (трюм / ESI) ручной выбор не перекрывает,
// а в предпросмотре пакета обмена видно, откуда тир.
test.describe('достоверность тира', () => {
  test('тир по сожжённому филаменту вручную не правится; ручной — правится', async ({ page }) => {
    await openMain(page, 'runs');
    // забег с тиром по ESI
    const esi = page.locator('.run-row', { has: page.locator('.chip.tier[title*="(ESI)"]') }).first();
    const chip = esi.locator('.chip.tier');
    const before = await chip.textContent();
    await chip.click();
    const ed = page.locator('.run-tier-edit');
    await expect(ed).toBeVisible();
    await expect(ed.getByTestId('tier-locked')).toContainText('по сожжённому филаменту');
    await expect(ed.locator('.fil-cell')).toHaveCount(0);
    await ed.getByRole('button', { name: 'Закрыть' }).click();
    await expect(chip).toHaveText(before ?? '');
    // забег с ручным тиром — сетка выбора на месте
    const manual = page.locator('.run-row', { has: page.locator('.chip.tier[title*="выбран вручную"]') }).first();
    await manual.locator('.chip.tier').click();
    await expect(page.locator('.run-tier-edit .fil-cell').first()).toBeVisible();
    await expect(page.locator('.run-tier-edit').getByTestId('tier-locked')).toHaveCount(0);
  });

  test('группа своих окон: тир по трюму одного окна — правка тира в строке группы закрыта (0.6.5)', async ({ page }) => {
    // филамент сжёг Alt (тир по трюму T2), у двух других окон — ручной T3, как у владельца до 0.6.5
    await openMain(page, 'runs', 'grptier=1');
    const row = page.locator('.run-row.grp[data-group="3"]');
    const chip = row.locator('.chip.tier');
    await expect(chip).toContainText('T2');
    await chip.click();
    const ed = page.locator('.run-tier-edit');
    await expect(ed).toBeVisible();
    await expect(ed.getByTestId('tier-locked')).toContainText('по сожжённому филаменту');
    await expect(ed.locator('.fil-cell')).toHaveCount(0);
    await ed.getByRole('button', { name: 'Закрыть' }).click();
    await expect(chip).toContainText('T2');
  });

  test('предпросмотр пакета: источник тира и type_id филамента', async ({ page }) => {
    await openMain(page, 'runs', 'share=on');
    // ручной тир — «не подтверждён»
    const manual = page.locator('.run-row', { has: page.locator('.chip.tier[title*="выбран вручную"]') }).first();
    await manual.getByTestId('share-row').click();
    const src = page.getByTestId('share-preview-tier-src');
    await expect(src).toHaveAttribute('data-src', 'manual');
    await expect(src).toContainText('вручную');
    await expect(page.getByTestId('share-preview')).toContainText('"tier_source"');
    await page.getByTestId('share-dialog-close').click();
    // тир по ESI — подтверждён, с type_id филамента
    const esi = page.locator('.run-row', { has: page.locator('.chip.tier[title*="(ESI)"]') }).first();
    await esi.getByTestId('share-row').click();
    await expect(page.getByTestId('share-preview-tier-src')).toHaveAttribute('data-src', 'esi');
    await expect(page.getByTestId('share-preview')).toContainText(/"filament_type_id":\s*4\d{4}/);
  });
});

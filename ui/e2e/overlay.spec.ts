import { test, expect, openOverlay } from './fixtures';

test.describe('оверлей', () => {
  test('забег: таймер идёт, три комнаты, прогноз и угрозы', async ({ page }) => {
    await openOverlay(page);
    const run = page.locator('.ov-run');
    await expect(run).toHaveCount(1);
    const timer = run.locator('.ov-timer');
    const t1 = await timer.textContent();
    await expect(timer).toHaveText(/^\d{1,2}:\d{2}$/);
    await page.waitForTimeout(2100);
    expect(await timer.textContent()).not.toBe(t1);

    await expect(run.locator('.ov-plan .seg')).toHaveCount(3);
    await expect(run.locator('.ov-plan .seg.s-done')).toHaveCount(1);
    await expect(run.locator('.ov-plan .seg.s-cur')).toHaveCount(1);
    await expect(run.locator('.ov-exit')).toHaveText(/^~\d+:\d{2}$/);
    await expect(run.locator('.ov-margin')).toContainText('в запасе');
    await expect(run.locator('.ov-room')).toContainText('Комната 2/3');
    await expect(run.locator('.ov-room')).toContainText('Ephialtes');
    // комната затянулась: «6:10 · дольше обычного на 3:10» жёлтым; обычная длительность не растёт
    const rt = run.getByTestId('ov-room-t');
    await expect(rt).toHaveClass(/slow/);
    await expect(rt).toContainText('дольше обычного на');
    const over1 = Number((await rt.textContent())!.match(/на (\d+):(\d\d)/)!.slice(1).reduce((a, x, i) => a + Number(x) * (i ? 1 : 60), 0));
    const el1 = Number((await rt.textContent())!.match(/^(\d+):(\d\d)/)!.slice(1).reduce((a, x, i) => a + Number(x) * (i ? 1 : 60), 0));
    await page.waitForTimeout(2100);
    const txt = (await rt.textContent())!;
    const toS = (m: RegExpMatchArray) => Number(m[1]) * 60 + Number(m[2]);
    expect(toS(txt.match(/^(\d+):(\d\d)/)!) - toS(txt.match(/на (\d+):(\d\d)/)!)).toBe(el1 - over1);

    // угрозы: скрам и нейт из журнала, сетка по справочнику (ⓘ)
    const th = run.locator('.th-block');
    await expect(th).toBeVisible();
    await expect(th.locator('.th-line.k-scram')).toContainText('Ephialtes Spearfisher');
    await expect(th.locator('.th-line.k-neut')).toContainText('ГДж');
    await expect(th.locator('.th-mob.ref').first()).toBeVisible();

    // клик по строке комнаты — все мобы, повторный — снова угрозы
    await run.locator('.ov-room').click();
    await expect(th).toBeHidden();
    await expect(run.getByText('Ephialtes Lancer')).toBeVisible();
    // у каждого моба — урон по нам за комнату, кто скрамит/нейтит — метками
    const mobs = run.getByTestId('room-mobs');
    await expect(mobs.locator('.th-head')).toContainText('урон по нам');
    const lancer = mobs.locator('.th-row', { hasText: 'Ephialtes Lancer' });
    await expect(lancer.locator('.th-dmg')).toHaveText(/^\d/);
    await expect(mobs.locator('.th-row', { hasText: 'Ephialtes Spearfisher' }).locator('.th-tag.log')).toContainText('скрам');
    await expect(mobs.locator('.th-row', { hasText: 'Ephialtes Dissipator' }).locator('.th-tag.log')).toContainText('нейт');
    await expect(mobs.locator('.th-total')).toContainText('всего за комнату');
    await run.locator('.ov-room').click();
    await expect(run.locator('.th-block')).toBeVisible();

    // подвал «Сегодня: N забегов · ср. 10:31 · +37,1 млн · 41 млн/ч»
    const foot = page.getByTestId('ov-foot');
    await expect(foot).toContainText('Сегодня:');
    await expect(foot).toHaveText(/Сегодня: \d+ забег\S* · ср\. \d+:\d\d · [+−][\d,]+ (млн|тыс\.|млрд) · [\d,]+ (млн|тыс\.|млрд)\/ч/);
    await expect(foot.getByTestId('ov-iskh')).toBeVisible();
  });

  test('кнопки шапки и меню филамента', async ({ page }) => {
    await openOverlay(page);
    await expect(page.locator('.ov-btn.close')).toBeVisible();
    await expect(page.getByTitle('Открыть главное окно')).toBeVisible();

    const chip = page.locator('.ov-btn.fil');
    await expect(chip).toContainText('T5');
    await chip.click();
    const menu = page.locator('.ov-menu');
    await expect(menu).toBeVisible();
    await expect(menu.locator('.fil-cell')).toHaveCount(7 * 5);
    await menu.locator('.fil-cell[title$=" Dark Filament"]', { hasText: '3' }).click();
    await expect(menu).toBeHidden();
    await expect(chip).toContainText('T3');
    await expect(chip).toContainText('Тьма');
    // тир в строке забега тоже сменился
    await expect(page.locator('.ov-run .chip.tier')).toContainText('T3');

    // сброс
    await chip.click();
    await page.locator('.ov-menu .fil-reset').click();
    await expect(chip).not.toContainText('T3');
  });

  test('развернуть — открывает главное окно', async ({ page }) => {
    await openOverlay(page);
    await page.getByTitle('Открыть главное окно').click();
    await expect(page.locator('.app h1')).toHaveText('Сейчас');
  });

  test('не успеваешь (?mock=danger)', async ({ page }) => {
    await openOverlay(page, 'mock=danger');
    const run = page.locator('.ov-run.v-danger');
    await expect(run).toBeVisible();
    await expect(run.locator('.ov-margin')).toContainText('не успеваешь');
    await expect(run.locator('.ov-margin')).toContainText('не хватит');
    await expect(run.locator('.ov-room')).toContainText('Комната 3/3');
    await expect(run.locator('.ov-plan .seg.s-done')).toHaveCount(2);
    // комната в пределах обычного: «2:30 из ~7:30», «из» не двигается
    const rt = run.getByTestId('ov-room-t');
    await expect(rt).not.toHaveClass(/slow/);
    await expect(rt).toContainText('из ~7:30');
    await page.waitForTimeout(2100);
    await expect(rt).toContainText('из ~7:30');
  });

  test('никто не в абиссе (?mock=idle): итог забега и ⚠ заряды', async ({ page }) => {
    await openOverlay(page, 'mock=idle');
    await expect(page.locator('.ov-run')).toHaveCount(0);
    await expect(page.locator('.ov-idle-row')).toHaveCount(2);
    // вышел 4 мин назад — строка-итог вместо «последний забег»
    const after = page.getByTestId('ov-after');
    await expect(after).toHaveCount(1);
    await expect(after).toContainText(/Лут \+.+ · филамент −.+ · расходники −.+ · итог [+−]/);
    // одна строка ⚠ — самая критичная
    const sup = page.getByTestId('ov-supply');
    await expect(sup).toHaveCount(1);
    await expect(sup).toContainText('максимум тратил');
    await expect(sup).toContainText('может не хватить');
    await expect(page.locator('.ov-hint.ok')).toContainText('трюм запомнен');
    await expect(page.locator('.ov-hint').filter({ hasText: 'Перед заходом' })).toHaveCount(1);
  });

  test('«сейчас жгу» из прошлой сессии — «T5?», не подтверждён (0.6.5)', async ({ page }) => {
    await openOverlay(page, 'mock=idle');
    const fil = page.getByTestId('ov-fil');
    await expect(fil).toContainText('T5');
    await expect(fil).not.toHaveClass(/stale/);
    await openOverlay(page, 'mock=idle&gap=1');
    await expect(fil).toHaveClass(/stale/);
    await expect(fil).toContainText('T5');
    await expect(fil.locator('.q')).toHaveText('?');
    expect(await fil.getAttribute('title')).toContain('прошлую сессию, не подтверждён');
  });

  test('только вышел, копии трюма нет (?mock=after): ждём копию трюма', async ({ page }) => {
    await openOverlay(page, 'mock=after');
    const after = page.getByTestId('ov-after');
    await expect(after).toHaveClass(/wait/);
    await expect(after).toContainText('ждём копию трюма');
    await expect(page.locator('.ov-hint.warn')).toHaveCount(0);
  });

  test('логи не найдены (?mock=nologs)', async ({ page }) => {
    await openOverlay(page, 'mock=nologs');
    await expect(page.locator('.ov-warn')).toContainText('Логи не найдены');
    await page.locator('.ov-warn .ov-link').click();
    await expect(page.locator('.app h1')).toHaveText('Сейчас');
  });

  test('только вошёл (?mock=start): быстрый выбор филамента', async ({ page }) => {
    await openOverlay(page, 'mock=start');
    const pick = page.locator('.ov-pick');
    await expect(pick).toBeVisible();
    await expect(pick).toContainText('филамент?');
    const chips = pick.locator('.ov-pick-chip');
    expect(await chips.count()).toBeGreaterThan(0);
    await chips.last().click();
    await expect(pick.locator('.ov-pick-chip.on')).toHaveCount(1);
    await expect(page.locator('.ov-room')).toContainText('ждём бой');
  });

  test('группа своих окон (?mock=group)', async ({ page }) => {
    await openOverlay(page, 'mock=group');
    await expect(page.locator('.ov-run')).toHaveCount(1);
    await expect(page.locator('.ov-grp')).toHaveText('2×');
    await expect(page.locator('.ov-run .ov-name')).toContainText('Main Pilot + Alt Pilot');
    await expect(page.locator('.ov-member')).toHaveCount(2);
  });

  test('уведомление о копии трюма (?toast=run, ?toast=baseline)', async ({ page }) => {
    await openOverlay(page, 'toast=run');
    await expect(page.locator('.ov-toast.k-run')).toContainText('Лут забега');
    await openOverlay(page, 'toast=baseline');
    await expect(page.locator('.ov-toast.k-baseline')).toContainText('Запомнил трюм');
  });

  test('вопрос: делить лут группы (?ask=split)', async ({ page }) => {
    await openOverlay(page, 'ask=split');
    const ask = page.locator('.ov-ask');
    await expect(ask).toContainText('делить поровну');
    await ask.getByRole('button', { name: 'Делить на 2' }).click();
    await expect(ask).toBeHidden();
    await page.waitForTimeout(1200); // следующий снимок не возвращает вопрос
    await expect(page.locator('.ov-ask')).toHaveCount(0);
  });

  test('«возможны»: врага ещё не видно, но в таких комнатах он бывает (?maybe=1)', async ({ page }) => {
    await openOverlay(page);
    await expect(page.getByTestId('th-maybe')).toHaveCount(0);
    await openOverlay(page, 'maybe=1');
    const line = page.getByTestId('th-maybe');
    await expect(line).toHaveText('?возможны: скрам (Ephialtes Spearfisher), сетка (Lucid Upholder)');
    await expect(line).toHaveAttribute('title', /ещё не видно/);
    await page.locator('.ov-run').screenshot({ path: '/tmp/maybe.png' });
  });

  test('вопрос: сколько человек делили лут (?ask=party)', async ({ page }) => {
    await openOverlay(page, 'ask=party');
    const ask = page.locator('.ov-ask');
    await expect(ask).toContainText('Сколько человек делили лут');
    await expect(ask).toContainText('Other Pilot');
    // в абисс входит максимум 3 корабля — вариантов «4» и «5» нет
    await expect(ask.locator('.ov-ask-btn')).toHaveText(['1', '2', '3']);
    await ask.getByRole('button', { name: '3', exact: true }).click();
    await expect(ask).toBeHidden();
  });

  test('EVE API не подключён (?esi=none): строка в оверлее ведёт на «Сейчас»', async ({ page }) => {
    await openOverlay(page);
    await expect(page.locator('.ov-esi')).toHaveCount(0);
    await openOverlay(page, 'esi=none');
    const line = page.locator('.ov-esi');
    await expect(line).toContainText('EVE API не подключён');
    await line.click();
    await expect(page.locator('.app h1')).toHaveText('Сейчас');
    await expect(page.getByTestId('esi-connect')).toBeVisible();
  });
});

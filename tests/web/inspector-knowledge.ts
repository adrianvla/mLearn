import { expect, type Locator, type Page } from '@playwright/test';

/**
 * Opens an inspected word's claim controls and returns the control that opened them.
 * A word with a knowledge state shows it under Inspect, where a word without one shows a plain
 * "Knowledge" button, enabled once the language's annotation skill is known.
 */
/**
 * Dismisses the desktop Inspector the way a learner does: Escape. Escape closes an open
 * Knowledge popover before the Inspector, so a second press is used only while it stays open.
 */
export async function closeInspector(page: Page) {
  const inspector = page.getByTestId('inspector-panel');
  await expect(inspector).toBeVisible();
  for (let press = 0; press < 2; press++) {
    await page.keyboard.press('Escape');
    const hidden = await inspector.waitFor({ state: 'hidden', timeout: 2_000 }).then(() => true, () => false);
    if (hidden) return;
  }
  await expect(inspector).toBeHidden();
}

export async function openKnowledge(scope: Page | Locator): Promise<Locator> {
  const inspect = scope.getByRole('button', { name: 'Inspect', exact: true });
  await expect(inspect).toBeEnabled();
  if (await inspect.getAttribute('aria-expanded') !== 'true') await inspect.click();
  // Open claims cover the body, so a second call closes them through their own control.
  const close = scope.getByRole('button', { name: 'Close Knowledge', exact: true });
  if (await close.count()) {
    await close.click();
    return scope.getByRole('button', { name: /^Knowledge/ }).first();
  }
  const stated = scope.getByRole('button', { name: /^Knowledge:/ });
  const unstated = scope.getByRole('button', { name: 'Knowledge', exact: true, disabled: false });
  await expect(stated.or(unstated).first()).toBeVisible();
  if (await stated.count() === 0) { await unstated.click(); return unstated; }
  await stated.click();
  return stated;
}

/** Chooses one of the Inspector's rarer actions from its More menu. */
export async function chooseMoreAction(page: Page, name: string) {
  await page.getByTestId('inspector-panel').getByRole('button', { name: 'More actions', exact: true }).click();
  await page.getByRole('menuitem', { name, exact: true }).click();
}

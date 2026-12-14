import { expect, type Locator, type Page } from '@playwright/test';

/**
 * Opens an inspected word's claim controls and returns the control that opened them.
 * A word with a knowledge state shows it in the footer; a word without one keeps
 * "Knowledge" under Inspect, enabled once the language's annotation skill is known.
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
  const opened = await inspect.getAttribute('aria-expanded') !== 'true';
  if (opened) await inspect.click();
  const stated = scope.getByRole('button', { name: /^Knowledge:/ });
  const unstated = scope.getByRole('button', { name: 'Knowledge', exact: true, disabled: false });
  await expect(stated.or(unstated).first()).toBeVisible();
  if (await stated.count() === 0) { await unstated.click(); return unstated; }
  if (opened) await inspect.click();
  await stated.click();
  return stated;
}

import { expect, type Locator, type Page } from '@playwright/test';
import type { Tap } from '@mlearn/contracts';

/** A tap that a test makes itself, on a word of a list without any help. */
export const fromList: Pick<Tap, 'environment' | 'thing' | 'cue'> = { environment: 'knowledge', cue: [],
  thing: { place: [0, 0], candidates: [], soundShown: false, meaningShown: false } };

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

/**
 * Opens an inspected word's claim controls from the More menu, whatever the word's state, and returns
 * the menu trigger, where focus returns when they close. The footer's Known action asserts instead.
 */
export async function openKnowledge(scope: Page | Locator): Promise<Locator> {
  const inspect = scope.getByRole('button', { name: 'Inspect', exact: true });
  await expect(inspect).toBeEnabled();
  if (await inspect.getAttribute('aria-expanded') !== 'true') await inspect.click();
  const more = scope.getByRole('button', { name: 'More actions', exact: true });
  // Open claims cover the body, so a second call closes them through their own control.
  const close = scope.getByRole('button', { name: 'Close Knowledge', exact: true });
  if (await close.count()) {
    await close.click();
    return more;
  }
  const page = 'page' in scope ? scope.page() : scope;
  await more.click();
  const adjust = page.getByRole('menuitem', { name: 'Adjust knowledge', exact: true });
  await expect(adjust).toBeEnabled();
  await adjust.click();
  await expect(scope.getByRole('button', { name: 'Close Knowledge', exact: true })).toBeVisible();
  return more;
}

/** Opens the Material of an inspected word that has a card: the pill shows the card, the card leads to the Material. */
export async function openSavedCard(inspector: Locator) {
  await inspector.getByRole('button', { name: 'mLearn card', exact: true }).click();
  await inspector.getByRole('button', { name: /^Open saved / }).click();
}

/** Chooses one of the Inspector's rarer actions from its More menu. */
export async function chooseMoreAction(page: Page, name: string) {
  await page.getByTestId('inspector-panel').getByRole('button', { name: 'More actions', exact: true }).click();
  await page.getByRole('menuitem', { name, exact: true }).click();
}

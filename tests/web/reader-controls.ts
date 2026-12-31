import { expect, type Page } from '@playwright/test';

/** Opens a control of the Reader. A narrow toolbar keeps it in More, and which one it is shows only when the toolbar is drawn. */
export async function openReaderControl(page: Page, name: 'View options' | 'Themes & Settings') {
  const button = page.getByRole('button', { name, exact: true });
  const more = page.getByTestId('reader-toolbar').getByRole('button', { name: 'More reader controls', exact: true });
  await expect(button.or(more).first()).toBeVisible();
  if (await button.isVisible()) return button.click();
  await more.click();
  await page.getByRole('menuitem', { name }).click();
}

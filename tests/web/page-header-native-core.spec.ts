import type { Locator, Page } from '@playwright/test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { expect, installPackage, test } from './journeys/fixture';
import { ankiPackage, openAdvanced, pickThrough } from './journeys/anki';

const box = async (target: Locator) => (await target.boundingBox())!;
const middle = ({ y, height }: { readonly y: number; readonly height: number }) => y + height / 2;
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });

for (const width of [390, 1280]) {
  test(`the way back and the title share a centre line on every page, at ${width}px @settings @knowledge @material`, async ({ page, nativeCore: _core }) => {
    await page.setViewportSize({ width, height: 844 });
    await installPackage(page);
    for (const [place, title] of [['/settings', 'Settings'], ['/settings?section=data', 'Data'], ['/plan', 'Plan'], ['/knowledge', 'Knowledge'], ['/materials', 'Material'], ['/review', 'Review']] as const) {
      await page.goto(place);
      const heading = page.getByRole('heading', { name: title, exact: true, level: 1 }).first();
      await expect(heading).toBeVisible();
      const [home, named] = await Promise.all([box(button(page, 'Home').first()), box(heading)]);
      expect(Math.abs(middle(home) - middle(named)), place).toBeLessThanOrEqual(0.5);
    }
  });

  test(`the note stands under the title, whatever stands before it, at ${width}px @settings`, async ({ page, nativeCore: _core }) => {
    await page.setViewportSize({ width, height: 844 });
    for (const [place, title, note] of [['/cards', 'Bring in cards', /^From another app/], ['/settings', 'Settings', /./]] as const) {
      await page.goto(place);
      const heading = page.getByRole('heading', { name: title, exact: true, level: 1 }).first();
      await expect(heading).toBeVisible();
      const line = heading.locator('xpath=ancestor::*[@data-testid="page-header-line"]/following-sibling::*[1]').getByText(note).last();
      expect(Math.abs((await box(line)).x - (await box(heading)).x), place).toBeLessThanOrEqual(0.5);
    }
  });

  test(`a state and the button beside it are as tall and share a centre, at ${width}px @settings @material`, async ({ page, nativeCore }) => {
    const work = await mkdtemp(path.join(tmpdir(), 'mlearn-row-'));
    try {
      const picks = { source: path.join(work, 'Vocabulary.apkg'), destination: path.join(work, 'unused.zip') };
      await ankiPackage(work, picks.source);
      await page.setViewportSize({ width, height: 844 });
      await installPackage(page);
      await pickThrough(page, nativeCore.url, picks);
      await page.goto('/settings?section=data');
      await button(page, 'Choose file to import').click();
      await openAdvanced(page);
      const type = page.getByTestId('imported-set').first();
      const [state, show] = [type.getByTestId('imported-set-state').locator(':scope > *'), type.getByRole('button', { name: /^(Show|Hide) / })];
      await expect(show).toBeVisible();
      // What is painted: a pointer button reaches past its surface with a transparent edge.
      const painted = await show.evaluate(node => {
        const { top, height } = node.getBoundingClientRect(), style = getComputedStyle(node);
        const reach = style.borderTopColor === 'rgba(0, 0, 0, 0)' ? parseFloat(style.borderTopWidth) : 0;
        return { y: top + reach, height: height - 2 * reach };
      });
      const badge = await box(state);
      expect(Math.abs(middle(badge) - middle(painted))).toBeLessThanOrEqual(0.5);
      expect(Math.abs(badge.height - painted.height)).toBeLessThanOrEqual(0.5);
    } finally { await rm(work, { recursive: true, force: true }); }
  });
}

import { expect, type Page } from '@playwright/test';

/** `@mlearn/ui/failure-notice` stand-in for harness stubs that already import React: alert message, action, detail behind Details. */
export const failureNoticeStub = `
  export const FailureNotice = ({ message, detail, children, testID }) => {
    const [open, setOpen] = React.useState(false);
    return <div data-testid={testID}>
      <span role="alert">{message}</span>
      {children}
      {detail ? <button aria-expanded={open} onClick={() => setOpen(value => !value)}>Details</button> : null}
      {open && detail ? <span data-testid="failure-detail">{detail}</span> : null}
    </div>;
  };
`;

/** The plain sentence is the alert. Only the number of a failure stands under Details; what a library said is nowhere. */
export async function expectFailure(page: Page, message: string, detail: string | null) {
  await expect(page.getByRole('alert')).toHaveText(message);
  await expect(page.getByTestId('failure-detail')).toHaveCount(0);
  if (detail === null) { await expect(page.getByRole('button', { name: 'Details', exact: true })).toHaveCount(0); return; }
  await page.getByRole('button', { name: 'Details', exact: true }).click();
  await expect(page.getByTestId('failure-detail')).toContainText(detail);
}

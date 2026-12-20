export function WindowChrome() { return null; }
export const windowControlsWidth = 0;
export async function subscribeWindowControls(handler: (width: number) => void): Promise<() => void> {
  handler(0);
  return () => {};
}

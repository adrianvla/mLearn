// Runs inside the installed webview. Only the file picker is replaced by a path.
export async function readCard(path) {
  async function native(request, expected) {
    const raw = await window.__TAURI_INTERNALS__.invoke('runtime_execute', { request: JSON.stringify(request) });
    const value = JSON.parse(raw);
    if (value.type !== expected) throw new Error(raw.slice(0, 300));
    return value;
  }
  async function visible(label, selector = `:is(button,[role="button"])[aria-label="${label}"]`, text) {
    const deadline = Date.now() + 20000;
    do {
      const button = Array.from(document.querySelectorAll(selector))
        .find(node => node.getClientRects().length && !node.closest('[aria-hidden="true"]')
          && (!text || node.textContent === text)
          && !node.matches(':disabled,[aria-disabled="true"]'));
      if (button) {
        button.scrollIntoView({ block: 'nearest' });
        const r = button.getBoundingClientRect();
        if (button.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2))) return button;
      }
      await new Promise(resolve => requestAnimationFrame(resolve));
    } while (Date.now() < deadline);
    throw new Error(`Missing ${label} at ${location.pathname}: ${document.body.innerText.slice(0, 400)}`);
  }
  await visible('Settings');
  const first = (await native({ type: 'recent_documents' }, 'documents')).sources.length === 0;
  if (first) {
    const packageId = 'org.mlearn.english';
    await native({ type: 'install_plugin', pluginId: packageId }, 'installed');
    await native({ type: 'open_document', path, packageId }, 'document');
    (await visible('Settings')).click();
    await visible('Settings heading', 'h1,h2,h3,[role="heading"],[role="header"]', 'Settings');
    (await visible('Home')).click();
    await visible('Open document', '[data-testid="home-open-read"]');
  }
  (await visible('Continue continuity')).click();
  const word = await visible('Children: untracked');
  if (!word.closest('[data-testid="reader-document-ready"]')?.innerText.includes('walked')) {
    throw new Error('English sentence not shown in Reader');
  }
  word.click();
  if (first) (await visible('Capture Children')).click();
  await visible('mLearn card');
  await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  return first ? 'saved' : 'reopened';
}

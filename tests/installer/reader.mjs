// Runs inside the installed webview. Only the file picker is replaced by a path.
// Returns the stored card, so that a later launch can be compared with the first.
export async function readCard(path) {
  async function native(request, expected) {
    const raw = await window.__TAURI_INTERNALS__.invoke('runtime_execute', { request: JSON.stringify(request) });
    const value = JSON.parse(raw);
    if (value.type !== expected) throw new Error(raw.slice(0, 300));
    return value;
  }
  const control = label => `:is(button,[role="button"])[aria-label="${label}"]`;
  async function visible(label, selector = control(label), ready = () => true) {
    const deadline = Date.now() + 20000;
    do {
      for (const button of document.querySelectorAll(selector)) {
        if (!button.getClientRects().length || button.closest('[aria-hidden="true"]')
          || button.matches(':disabled,[aria-disabled="true"]') || !ready(button)) continue;
        button.scrollIntoView({ block: 'nearest' });
        const r = button.getBoundingClientRect();
        if (r.width && r.height && button.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2))) return button;
      }
      await new Promise(resolve => requestAnimationFrame(resolve));
    } while (Date.now() < deadline);
    throw new Error(`Missing ${label} at ${location.pathname}: ${document.body.innerText.slice(0, 400)}`);
  }
  await visible('Settings');
  const first = (await native({ type: 'recent_documents' }, 'documents')).sources.length === 0;
  if (first) {
    const packageId = 'org.mlearn.english';
    await native({ type: 'install_package', command: { pluginId: packageId, commandId: 'installer-english' } }, 'installed');
    await native({ type: 'open_document', path, packageId }, 'document');
    (await visible('Settings')).click();
    await visible('Settings heading', 'h1,h2,h3,[role="heading"],[role="header"]', node => node.textContent === 'Settings');
    (await visible('Home')).click();
    await visible('Open document', '[data-testid="home-open-read"]');
  }
  (await visible('Continue continuity')).click();
  const page = '[data-testid="reader-document-ready"] [role="document"]';
  const word = await visible('Children walked home.', `${page} ${control('Children: untracked')}`,
    node => node.closest('section')?.textContent.replace(/\s+/g, ' ').includes('Children walked home.'));
  word.click();
  const footer = '[data-testid="inspector-panel"] [data-testid="inspector-footer"]';
  const action = label => visible(label, `${footer} ${control(label)}`);
  if (first) (await action('Capture Children')).click();
  await action('mLearn card');
  const { page: stored } = await native({ type: 'materials',
    query: { after: null, query: '', sourceId: null, includeExcluded: false } }, 'materials');
  if (stored.items.length !== 1) throw new Error(`Expected one card, found ${stored.items.length}`);
  const { id, content } = stored.items[0];
  const text = content.sense?.definitions[0] ?? content.meaning;
  if (!id || !/^child/i.test(content.phrase) || !text?.trim() || !content.source?.text.includes('Children walked home.')) {
    throw new Error(`The card is not the captured word: ${JSON.stringify(stored.items[0]).slice(0, 400)}`);
  }
  const plain = value => value.replace(/\s+/g, ' ').trim();
  await visible(`the definition "${text}"`, '[data-testid="inspector-panel"]',
    node => plain(node.innerText).includes(plain(text)));
  await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  return { state: first ? 'saved' : 'reopened',
    card: { id, phrase: content.phrase, meaning: content.meaning, sentence: content.source.text } };
}

/// <reference types="node" />
import { readFile, writeFile } from 'node:fs/promises';
import { crc32 } from 'node:zlib';
import type { Page } from '@playwright/test';
import { execute, type NativeCore } from './journeys/fixture';

export type Chapter = { readonly title: string; readonly paragraphs: readonly string[]; readonly picture?: boolean;
  /** Only the picture, without a heading or a word. */
  readonly plate?: boolean };

/** The desktop host serves the pictures of a book; the browser harness has no such service. */
export async function servePictures(page: Page, native: NativeCore) {
  await page.route(`${native.url}/invoke`, async route => {
    const body = route.request().postDataJSON();
    if (body?.command !== 'document_image_uri') { await route.fallback(); return; }
    const reply = await execute(native, { type: 'document_resource', sourceId: body.args.sourceId, resourceId: body.args.resourceId });
    if (reply.type !== 'document_resource') { await route.fulfill({ status: 500, json: { error: reply.message } }); return; }
    const bytes = await readFile(reply.location.path);
    await route.fulfill({ json: { value: `data:${reply.location.mimeType};base64,${bytes.toString('base64')}` } });
  });
}

/** Files as they are, one after the other, which is all an EPUB needs. */
function archive(entries: readonly (readonly [string, string])[]) {
  const parts: Buffer[] = [], directory: Buffer[] = [];
  let offset = 0;
  for (const [name, text] of entries) {
    const path = Buffer.from(name), data = Buffer.from(text), sum = crc32(data);
    const local = Buffer.alloc(30), central = Buffer.alloc(46);
    local.writeUInt32LE(0x04034b50, 0); local.writeUInt16LE(20, 4); local.writeUInt16LE(0x800, 6); local.writeUInt16LE(0x21, 12);
    local.writeUInt32LE(sum, 14); local.writeUInt32LE(data.length, 18); local.writeUInt32LE(data.length, 22); local.writeUInt16LE(path.length, 26);
    central.writeUInt32LE(0x02014b50, 0); central.writeUInt16LE(20, 4); local.copy(central, 6, 4, 30); central.writeUInt32LE(offset, 42);
    parts.push(local, path, data); directory.push(central, path);
    offset += local.length + path.length + data.length;
  }
  const listing = Buffer.concat(directory), end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0); end.writeUInt16LE(entries.length, 8); end.writeUInt16LE(entries.length, 10);
  end.writeUInt32LE(listing.length, 12); end.writeUInt32LE(offset, 16);
  return Buffer.concat([...parts, listing, end]);
}

/** An EPUB of invented text. `{漢字|かんじ}` in a paragraph is printed with its reading. */
export async function writeBook(file: string, title: string, chapters: readonly Chapter[], vertical = false) {
  const printed = (text: string) => text.replace(/\{([^|]+)\|([^}]+)\}/g, '<ruby>$1<rt>$2</rt></ruby>');
  const items = chapters.map((_, index) => `<item id="c${index}" href="c${index}.xhtml" media-type="application/xhtml+xml"/>`).join('');
  await writeFile(file, archive([
    ['mimetype', 'application/epub+zip'],
    ['META-INF/container.xml', '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="EPUB/package.opf" media-type="application/oebps-package+xml"/></rootfiles></container>'],
    ['EPUB/package.opf', `<?xml version="1.0" encoding="UTF-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">${title}</dc:identifier><dc:title>${title}</dc:title><dc:language>${vertical ? 'ja' : 'en'}</dc:language><meta property="dcterms:modified">2026-01-01T00:00:00Z</meta></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="picture" href="picture.svg" media-type="image/svg+xml"/>${items}</manifest><spine${vertical ? ' page-progression-direction="rtl"' : ''}>${chapters.map((_, index) => `<itemref idref="c${index}"/>`).join('')}</spine></package>`],
    ['EPUB/nav.xhtml', `<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Contents</title></head><body><nav epub:type="toc"><ol>${chapters.map((chapter, index) => `<li><a href="c${index}.xhtml#p0">${chapter.title}</a></li>`).join('')}</ol></nav></body></html>`],
    ['EPUB/picture.svg', '<svg xmlns="http://www.w3.org/2000/svg" width="600" height="1500" viewBox="0 0 600 1500"><rect width="600" height="1500" fill="#357"/><circle cx="300" cy="750" r="250" fill="#fc6"/></svg>'],
    ...chapters.map((chapter, index) => [`EPUB/c${index}.xhtml`, `<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>${chapter.title}</title>${vertical ? '<style>body { writing-mode: vertical-rl; }</style>' : ''}</head><body>${chapter.plate ? '' : `<h1 id="p0">${chapter.title}</h1>`}${
      chapter.picture || chapter.plate ? `<p${chapter.plate ? ' id="p0"' : ''}><img src="picture.svg" alt="A sun"/></p>` : ''}${chapter.paragraphs.map((text, at) => `<p id="p${at + 1}">${printed(text)}</p>`).join('')}</body></html>`] as const),
  ]));
}

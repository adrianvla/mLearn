// Puts the page of the letter shape test into the app, for a build that is only made for this test, and takes it out again.
//   node tests/shapes/place.mjs [--remove]
import { copyFile, mkdir, rm, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const app = new URL('../../apps/client/src/', import.meta.url);
const route = new URL('app/letter-shapes.tsx', app), folder = new URL('letter-shapes/', app);
await rm(route, { force: true });
await rm(folder, { recursive: true, force: true });
if (!process.argv.includes('--remove')) {
  await mkdir(folder);
  for (const name of ['ShapesPage.tsx', 'ShapesDocument.tsx', 'shapes.json']) await copyFile(new URL(name, import.meta.url), new URL(name, folder));
  await writeFile(route, "export { default } from '../letter-shapes/ShapesPage';\n");
  console.log(`Placed in ${fileURLToPath(app)}`);
}

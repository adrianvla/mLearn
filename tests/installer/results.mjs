import { mkdir, readFile, readdir, stat, writeFile } from 'node:fs/promises';

const cases = {
  classroom: ['standard-user', 'accent', 'offline', 'silent', 'twice', 'upgrade', 'uninstall'],
  missing: ['offline', 'webview2'],
  dmg: ['mount', 'install', 'read-save', 'restart', 'upgrade'],
};
await mkdir('evidence', { recursive: true });
for (const name of cases[process.env.SCENARIO]) {
  const path = `evidence/${name}.json`;
  try {
    const result = JSON.parse((await readFile(path, 'utf8')).replace(/^\uFEFF/, ''));
    console.log(name, result);
    if (result.status !== 'PASS') process.exitCode = 1;
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
    const reason = await readFile('evidence/failure.txt', 'utf8').catch(err => {
      if (err.code === 'ENOENT') return 'Setup stopped before this case. See failed job step.';
      throw err;
    });
    console.error(name, reason);
    await writeFile(path, JSON.stringify({ status: 'FAIL', reason }));
    process.exitCode = 1;
  }
}
// The installers are kept for a shorter time than the evidence.
const sizes = {};
for (const name of await readdir('installers')) sizes[name] = (await stat(`installers/${name}`)).size;
console.log('installer bytes', sizes);
await writeFile('evidence/sizes.json', JSON.stringify(sizes));

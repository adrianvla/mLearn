// Extract props once, then keep the extractor watching beside Expo so prop
// changes in @mlearn/ui reach the gallery through Fast Refresh.
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const extractor = fileURLToPath(new URL('./extract-props.mjs', import.meta.url));
const once = spawn(process.execPath, [extractor], { cwd: root, stdio: 'inherit' });
const code = await new Promise(resolve => once.on('exit', resolve));
if (code !== 0) process.exit(code ?? 1);

const children = [
  spawn(process.execPath, [extractor, '--watch'], { cwd: root, stdio: 'inherit' }),
  spawn('npx', ['expo', 'start', ...process.argv.slice(2)], { cwd: root, stdio: 'inherit' }),
];
const stop = () => { for (const child of children) child.kill('SIGTERM'); };
process.on('SIGINT', stop);
process.on('SIGTERM', stop);
for (const child of children) child.on('exit', status => { stop(); process.exitCode = status ?? 0; });

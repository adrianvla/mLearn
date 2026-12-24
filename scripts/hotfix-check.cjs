/**
 * Installs and starts the Python backend with the app's own compiled code.
 * Only Electron itself is replaced, so pip gets exactly the lists the app builds.
 *
 *   node scripts/hotfix-check.cjs run <ja-all|ja-no-voice|es> <empty folder>
 *   node scripts/hotfix-check.cjs compare-tests <before.json> <after.json>
 *
 * Needs `npx tsc -p src/electron/tsconfig.json` first.
 */

const fs = require('fs');
const http = require('http');
const Module = require('module');
const net = require('net');
const path = require('path');
const { spawnSync } = require('child_process');

const REPO = path.join(__dirname, '..');
const BACKEND_PORT = 7752;
const STEP_TIMEOUT_MS = 60 * 60 * 1000;

const SCENARIOS = {
  'ja-all': { language: 'ja', includeLLM: true, includeOCR: true, includeVoice: true },
  'ja-no-voice': { language: 'ja', includeLLM: true, includeOCR: true, includeVoice: false },
  es: { language: 'es', includeLLM: true, includeOCR: true, includeVoice: true },
};

const isIntelMac = process.platform === 'darwin' && process.arch === 'x64';
const isAppleSilicon = process.platform === 'darwin' && process.arch === 'arm64';

function check(condition, message) {
  if (!condition) throw new Error(`FAILED: ${message}`);
  console.log(`[check] OK: ${message}`);
}

/** Loads the compiled app code with a stand-in for Electron that records what the windows would get. */
function loadApp(userData) {
  const anything = new Proxy(function stub() {}, {
    get: (_target, key) => {
      if (key === 'then') return undefined;
      if (key === Symbol.toPrimitive) return () => '';
      return anything;
    },
    apply: () => anything,
    construct: () => anything,
  });
  const sent = [];
  const listeners = new Map();
  const webContents = {
    send: (channel, ...args) => {
      sent.push({ channel, args });
      if (channel !== 'pip-progress') console.log(`[window] ${channel} ${JSON.stringify(args).slice(0, 300)}`);
    },
  };
  const electron = {
    app: {
      isPackaged: false,
      getPath: () => userData,
      getVersion: () => require(path.join(REPO, 'package.json')).version,
      on: () => undefined,
      whenReady: () => Promise.resolve(),
    },
    BrowserWindow: { getAllWindows: () => [{ isDestroyed: () => false, webContents }] },
    ipcMain: {
      on: (channel, handler) => listeners.set(channel, handler),
      handle: () => undefined,
      removeHandler: () => undefined,
    },
    webContents: { getAllWebContents: () => [webContents] },
  };
  const load = Module._load;
  Module._load = function loadWithStub(request, ...rest) {
    if (request !== 'electron') return load.call(this, request, ...rest);
    return new Proxy(electron, { get: (target, key) => target[key] ?? anything });
  };

  const compiled = (file) => require(path.join(REPO, 'dist-electron', file));
  const { IPC_CHANNELS } = compiled('shared/constants.js');
  const settings = compiled('electron/services/settings.js');
  const backend = compiled('electron/services/pythonBackend.js');
  settings.setupSettingsIPC();
  backend.setupPythonBackendIPC();
  const event = { reply: webContents.send, sender: webContents };
  return {
    IPC_CHANNELS,
    settings,
    backend,
    sent,
    emit: (channel, ...args) => listeners.get(channel)(event, ...args),
  };
}

async function waitFor(description, test, timeout = STEP_TIMEOUT_MS) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const result = await test();
    if (result) return result;
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
  throw new Error(`FAILED: timed out waiting for ${description}`);
}

function isHealthy() {
  return new Promise((resolve) => {
    const request = http.get({ host: '127.0.0.1', port: BACKEND_PORT, path: '/health', timeout: 3000 }, (response) => {
      response.resume();
      resolve(response.statusCode === 200);
    });
    request.on('error', () => resolve(false));
    request.on('timeout', () => { request.destroy(); resolve(false); });
  });
}

function isPortFree() {
  return new Promise((resolve) => {
    const socket = net.connect(BACKEND_PORT, '127.0.0.1');
    socket.on('connect', () => { socket.destroy(); resolve(false); });
    socket.on('error', () => resolve(true));
  });
}

async function stopBackend(app) {
  app.backend.terminatePythonBackend();
  await waitFor('the backend to stop', isPortFree, 60 * 1000);
}

function missingModules(app) {
  return app.sent
    .filter(({ channel }) => channel === app.IPC_CHANNELS.INSTALLER_NETWORK_ERROR)
    .map(({ args }) => args[0].message);
}

const SAMPLES = {
  ja: { text: '今日は良い天気です。', word: '天気', image: 'HELLO', read: '' },
  // "casa" is the only word in the Spanish dictionary that is published at the moment.
  es: { text: 'Hola mundo', word: 'casa', image: 'Hola mundo', read: 'Hola' },
};

function getPython(userData) {
  return process.platform === 'win32'
    ? path.join(userData, 'env', 'python.exe')
    : path.join(userData, 'env', 'bin', 'python3');
}

/** Uses the backend like the windows do: split text, look a word up, read an image, speak. */
async function useBackend(app, userData) {
  const { language, voiceEnabled } = app.settings.loadSettings();
  const sample = SAMPLES[language];
  const post = async (route, body) => {
    const isForm = body instanceof FormData;
    const response = await fetch(`http://127.0.0.1:${BACKEND_PORT}${route}`, {
      method: 'POST',
      headers: { Authorization: `Bearer ${app.backend.getQuitToken()}`, ...(isForm ? {} : { 'Content-Type': 'application/json' }) },
      body: isForm ? body : JSON.stringify(body),
      signal: AbortSignal.timeout(STEP_TIMEOUT_MS),
    });
    if (!response.ok) throw new Error(`FAILED: ${route} answered ${response.status}: ${await response.text()}`);
    return response;
  };

  const { tokens } = await (await post('/tokenize', { text: sample.text, language })).json();
  check(tokens.length > 1, `text is split into words (${tokens.length})`);
  const { data } = await (await post('/translate', { word: sample.word, language, dictionary_target_language: 'en' })).json();
  check(data.length > 0, 'a word is found in the dictionary');

  // Reading Japanese images needs torch, which no longer exists for Intel Macs.
  if (!isIntelMac || language !== 'ja') {
    const imagePath = path.join(userData, 'hotfix-check.png');
    const drawing = spawnSync(getPython(userData), ['-c', [
      'import sys',
      'from PIL import Image, ImageDraw, ImageFont',
      "image = Image.new('RGB', (800, 200), 'white')",
      "ImageDraw.Draw(image).text((40, 50), sys.argv[2], fill='black', font=ImageFont.load_default(size=80))",
      'image.save(sys.argv[1])',
    ].join('\n'), imagePath, sample.image], { encoding: 'utf-8' });
    check(drawing.status === 0, `test image drawn ${drawing.stderr}`);
    const form = new FormData();
    form.append('file', new Blob([fs.readFileSync(imagePath)]), 'image.png');
    form.append('language', language);
    const { boxes } = await (await post('/ocr', form)).json();
    check(boxes.length > 0 && boxes.some(({ text }) => text.includes(sample.read)), `text in an image is read: ${JSON.stringify(boxes.map(({ text }) => text))}`);
  }

  if (voiceEnabled && language === 'ja' && !isIntelMac) {
    const audio = await (await post('/voice/tts', { text: sample.text, language, provider: 'kokoro' })).arrayBuffer();
    check(audio.byteLength > 20000, `Japanese is spoken (${audio.byteLength} bytes)`);
  }
}

/** What the setup window does: install the runtime and modules, then the language, then save. */
async function install(userData, scenario) {
  const app = loadApp(userData);
  const { language, ...options } = scenario;
  await app.backend.startPythonInstall(options);
  await waitFor('the installation', () => app.sent.some(({ channel, args }) => (
    channel === app.IPC_CHANNELS.INSTALLER_AWAITING_CHOICE || args[0] === 'Installation complete'
  )));
  check(!app.sent.some(({ channel }) => channel === app.IPC_CHANNELS.INSTALLER_AWAITING_CHOICE), 'runtime and packages installed');
  check(missingModules(app).length === 0, `no module is missing ${missingModules(app).join(' ')}`);
  await waitFor('/health after the installation', isHealthy);

  app.emit(app.IPC_CHANNELS.INSTALL_LANGUAGE_DATA, language, 'en', options);
  const result = await waitFor('the language data', () => app.sent.find(({ channel }) => (
    channel === app.IPC_CHANNELS.LANGUAGE_DATA_INSTALLED || channel === app.IPC_CHANNELS.LANGUAGE_DATA_INSTALL_ERROR
  )));
  check(result.channel === app.IPC_CHANNELS.LANGUAGE_DATA_INSTALLED, `language data installed ${JSON.stringify(result.args[0].error ?? '')}`);
  const packageErrors = app.sent.filter(({ args }) => /could not be installed|import checks failed/.test(String(args[0])));
  // Reading Japanese images needs torch, which no longer exists for Intel Macs.
  const expected = isIntelMac && language === 'ja' ? /^ERROR: Python requirement import checks failed: FAIL:manga_ocr: No module named 'manga_ocr'$/ : /^$/;
  check(packageErrors.every(({ args }) => expected.test(args[0])), `language packages installed and loadable ${JSON.stringify(packageErrors)}`);

  await app.settings.saveSettings({
    ...app.settings.loadSettings(),
    language,
    dictionaryTargetLanguages: { [language]: 'en' },
    llmEnabled: options.includeLLM,
    ocrEnabled: options.includeOCR,
    voiceEnabled: options.includeVoice,
  });
  await stopBackend(app);
}

/** What the app does at every later start. */
async function start(userData, { voice, expectMissing, use }) {
  const app = loadApp(userData);
  if (voice) await app.settings.saveSettings({ ...app.settings.loadSettings(), voiceEnabled: true });
  await app.backend.findPython();
  await waitFor('/health', isHealthy);
  const channels = app.sent.map(({ channel }) => channel);
  check(
    channels.lastIndexOf(app.IPC_CHANNELS.SUCCESSFUL_INSTALL) > channels.lastIndexOf(app.IPC_CHANNELS.INSTALL_STARTED),
    'the progress window is closed again and /health answers',
  );
  const missing = missingModules(app);
  if (expectMissing) check(missing.length === 1 && missing[0].includes(expectMissing), `the window names the missing module: ${missing}`);
  else check(missing.length === 0, `no module is missing ${missing.join(' ')}`);
  if (use) {
    await useBackend(app, userData);
    // The app restarts the backend after the setup and after a change of language or modules.
    const token = app.backend.getQuitToken();
    app.backend.restartPythonBackend();
    await waitFor('the backend to restart', async () => app.backend.getQuitToken() && app.backend.getQuitToken() !== token && isHealthy(), 3 * 60 * 1000);
    check(true, 'the backend restarts');
  }
  await stopBackend(app);
}

function checkImports(userData, language, voice) {
  const python = getPython(userData);
  const imports = ['import fastapi, uvicorn, numpy', 'import paddle', 'import paddleocr', 'import cv2'];
  if (!isIntelMac) imports.push('import torch, transformers');
  if (language === 'ja') {
    imports.push('import sudachipy', 'import rapidocr', 'import onnxruntime');
    if (!isIntelMac) imports.push('import manga_ocr');
  }
  if (language === 'es') imports.push('import es_core_news_sm; assert len(es_core_news_sm.load()("Hola mundo")) == 2');
  if (voice && !isIntelMac) {
    imports.push('import torchaudio, soundfile, faster_whisper, silero_vad, kokoro');
    if (language === 'ja') imports.push('from misaki import ja; result = ja.JAG2P()("今日は良い天気です。"); print(ascii(result)); assert result[0]');
    if (isAppleSilicon) imports.push('from mlx_audio.stt import load', 'from mlx_audio.tts import load_model');
  }
  const failed = imports.filter((code) => {
    const run = spawnSync(python, ['-X', 'utf8', '-c', code], { encoding: 'utf-8' });
    if (run.status !== 0) console.log(`[import] ${code}\n${run.stdout}${run.stderr}`);
    return run.status !== 0;
  });
  check(failed.length === 0, `the packages the app needs can be imported ${failed.join(' | ')}`);
  console.log(spawnSync(python, ['-m', 'pip', 'freeze'], { encoding: 'utf-8' }).stdout);
}

/** Every step is its own process, like every start of the app. */
function step(title, args, { offline = false } = {}) {
  console.log(`\n===== ${title} =====`);
  const blocked = 'http://127.0.0.1:9';
  const run = spawnSync(process.execPath, [__filename, ...args], {
    stdio: 'inherit',
    env: {
      ...process.env,
      PYTHONNOUSERSITE: '1',
      ...(offline ? { PIP_INDEX_URL: `${blocked}/simple`, HTTP_PROXY: blocked, HTTPS_PROXY: blocked, NO_PROXY: '127.0.0.1' } : {}),
    },
  });
  if (run.status !== 0) throw new Error(`FAILED: ${title}`);
}

async function run(name, folder) {
  const scenario = SCENARIOS[name];
  if (!scenario || !folder) throw new Error('Usage: hotfix-check.cjs run <ja-all|ja-no-voice|es> <empty folder>');
  const userData = path.resolve(folder);
  fs.mkdirSync(userData, { recursive: true });
  if (fs.readdirSync(userData).length > 0) throw new Error(`${userData} is not empty`);
  // The app stops whatever uses its port, so never run next to a real mLearn.
  if (!await isPortFree()) throw new Error(`Port ${BACKEND_PORT} is in use; quit mLearn first`);

  step('First installation', ['install', name, userData]);
  step('Next start', ['start', userData, 'use']);
  checkImports(userData, scenario.language, scenario.includeVoice);
  step('Start without internet', ['start', userData], { offline: true });
  if (scenario.includeVoice) return;

  // Issue #47: the runtime is there, Voice is on, but its packages are missing.
  step('Voice on but not installed, without internet', ['start', userData, 'voice', ...(isIntelMac ? [] : ['expect-voice-missing'])], { offline: true });
  step('Voice on but not installed, with internet', ['start', userData, 'voice', 'use']);
  checkImports(userData, scenario.language, true);
}

function compareTests(beforeFile, afterFile) {
  const failures = (file) => {
    const { testResults } = JSON.parse(fs.readFileSync(file, 'utf-8'));
    return new Set(testResults.filter(({ status }) => status === 'failed').flatMap(({ name, assertionResults }) => {
      const testFile = name.replace(/\\/g, '/').replace(/^.*?\/(?=(src|test|extension|examples)\/)/, '');
      const failed = assertionResults.filter(({ status }) => status === 'failed');
      return failed.length > 0 ? failed.map(({ fullName }) => `${testFile} > ${fullName}`) : [testFile];
    }));
  };
  const before = failures(beforeFile);
  const after = failures(afterFile);
  console.log(`Failing before the hotfix as well:\n${[...after].filter((test) => before.has(test)).join('\n') || 'none'}`);
  // A file that could not be loaded before says nothing about its single tests.
  const added = [...after].filter((test) => !before.has(test) && !before.has(test.split(' > ')[0]));
  check(added.length === 0, `no test fails that passed in v2.9.11\n${added.join('\n')}`);
}

async function main([command, ...args]) {
  if (command === 'run') return run(...args);
  if (command === 'install') return install(args[1], SCENARIOS[args[0]]);
  if (command === 'start') return start(args[0], { voice: args.includes('voice'), use: args.includes('use'), expectMissing: args.includes('expect-voice-missing') && 'Voice' });
  if (command === 'compare-tests') return compareTests(...args);
  throw new Error(`Unknown command: ${command}`);
}

main(process.argv.slice(2)).then(() => process.exit(0), (error) => {
  console.error(error);
  process.exit(1);
});

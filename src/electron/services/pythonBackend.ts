/**
 * Python Backend Service
 * Handles downloading, installing, and managing the Python backend
 */

import fs from 'fs';
import path from 'path';
import https from 'https';
import http from 'http';
import crypto from 'crypto';
import { spawn, exec, execSync, ChildProcess } from 'child_process';
import { ipcMain, app, BrowserWindow } from 'electron';
import * as tar from 'tar';
import { IPC_CHANNELS, PYTHON_BACKEND_PORT, DEFAULT_RUNTIME_CATALOG_URL, LOG_PATTERN_PREFIX, LOG_PATTERN_VERSION } from '../../shared/constants';
import type { InstallOptions, InstallerState, PipProgress, RuntimeCatalog, RuntimeCatalogEntry } from '../../shared/types';
import { DEFAULT_SETTINGS } from '../../shared/types';
import {
  getResourcePath,
  getUserDataPath,
  getPythonExecutablePath,
  getPipExecutablePath,
  getRuntimeTarget,
  isWindows
} from '../utils/platform';
import { hasSettingsFile, loadLangData, loadSettings } from './settings';
import { getLanguageDataRoot } from './languageDataService';
import { getCurrentWindow, getMainWindow } from './windowManager';
import { getLogger, type LogLevel } from '../../shared/utils/logger';
import { getPythonExecutableCandidates, getRuntimeRootFromExecutable, type PipCommand } from './pythonRuntimePaths';
import { buildPipGroups, describePipFailures, installPipGroups, isTorchAvailable, type PipGroup, type PythonModule } from './pythonPackages';
import { probeMirrorCatalog } from './catalogMirrors';
import { downloadFileWithProgress } from '../utils/downloadManager';

const pyLog = getLogger('python');
const lifecycleLog = getLogger('python.lifecycle');
const log = getLogger('electron.pythonBackend');

const POSIX_SIGNAL_DESCRIPTIONS: Readonly<Record<string, string>> = {
  SIGTERM: 'terminated',
  SIGINT: 'interrupted',
  SIGKILL: 'force-killed (out of memory or external kill)',
  SIGSEGV: 'segmentation fault (native crash)',
  SIGBUS: 'bus error (memory alignment / mmap failure)',
  SIGABRT: 'aborted (assertion or fatal error)',
  SIGFPE: 'floating-point exception',
  SIGILL: 'illegal instruction',
  SIGHUP: 'hangup',
  SIGPIPE: 'broken pipe',
};

function describeExitReason(code: number | null, signal: NodeJS.Signals | null): string {
  if (signal) {
    const desc = POSIX_SIGNAL_DESCRIPTIONS[signal];
    return desc ? `${signal} (${desc})` : signal;
  }
  if (code === null) return 'unknown';
  if (code === 0) return 'exit 0 (clean)';
  if (code === 1) return 'exit 1 (uncaught Python exception)';
  if (code === 2) return 'exit 2 (argument or import error)';
  if (code > 128) {
    const sigNum = code - 128;
    return `exit ${code} (signal ${sigNum})`;
  }
  return `exit ${code}`;
}

function readLogTail(filePath: string, maxBytes: number): string {
  try {
    const stat = fs.statSync(filePath);
    const start = Math.max(0, stat.size - maxBytes);
    const fd = fs.openSync(filePath, 'r');
    try {
      const buf = Buffer.alloc(stat.size - start);
      fs.readSync(fd, buf, 0, buf.length, start);
      return buf.toString('utf8');
    } finally {
      fs.closeSync(fd);
    }
  } catch {
    return '';
  }
}

function buildCrashSummary(
  code: number | null,
  signal: NodeJS.Signals | null,
  recentTail: readonly string[],
): string {
  const reason = describeExitReason(code, signal);
  const sections: string[] = [
    `The Python backend stopped unexpectedly: ${reason}.`,
  ];

  const userData = getUserDataPath();
  const crashPath = path.join(userData, 'logs', 'python_crash.log');
  const pythonLogPath = path.join(userData, 'logs', 'python.log');

  const crashTail = readLogTail(crashPath, 4096).trim();
  if (crashTail) {
    sections.push(`--- python_crash.log (tail) ---\n${crashTail}`);
  }

  if (recentTail.length > 0) {
    sections.push(`--- recent stdout (last ${recentTail.length}) ---\n${recentTail.join('\n')}`);
  } else {
    const pythonTail = readLogTail(pythonLogPath, 2048).trim();
    if (pythonTail) {
      sections.push(`--- python.log (tail) ---\n${pythonTail}`);
    }
  }

  sections.push(`Logs: ${path.join(userData, 'logs')}`);
  return sections.join('\n\n');
}

// State
let pythonChildProcess: ChildProcess | null = null;
let pythonSuccessInstall = false;
let isFirstTimeSetup = false;
let serverLoaded = false;
let installInProgress = false;
let waitingForInstallChoice = false;
let pendingInstallOptions: InstallOptions = { includeLLM: true, includeOCR: true, includeVoice: true };
let serverLoadCheckInterval: NodeJS.Timeout | null = null;

let quitToken: string | null = null;
const quitTokenListeners = new Set<(token: string) => void>();

// Buffered error state so the renderer can retrieve it even if it mounts
// after the Python process exits.
let pendingCriticalError: string | null = null;
let pendingStartupStatusMessage: string | null = null;
let activePipProcess: ChildProcess | null = null;
// Changes when an installation starts or is cancelled; older runs stop at their next step.
let installRun = 0;
let selectedPythonExecutablePath: string | null = null;
const plannedBackendShutdowns = new WeakSet<ChildProcess>();
let backendRestartAfterExit: ChildProcess | null = null;

const PACKAGE_SIZE_ESTIMATES_BYTES: Readonly<Record<string, number>> = {
  core: 500 * 1024 * 1024,
  ocr: 3000 * 1024 * 1024,
  llm: 5000 * 1024 * 1024,
  voice: 4000 * 1024 * 1024,
  python: 150 * 1024 * 1024,
};

// Paths
const resPath = getResourcePath();
const userDataPath = getUserDataPath();
const downloadPath = path.join(userDataPath, 'python.tar.gz');
const extractPath = path.join(userDataPath, 'py');
const envPath = path.join(userDataPath, 'env');
const pythonVersionPath = path.join(userDataPath, 'python-version.txt');
const runtimeReceiptPath = path.join(userDataPath, 'python-install-receipt.json');

interface RuntimeInstallReceipt {
  sha256: string;
  version: string;
  installedAt: string;
}

function readRuntimeReceipt(): RuntimeInstallReceipt | null {
  try {
    if (fs.existsSync(runtimeReceiptPath)) {
      return JSON.parse(fs.readFileSync(runtimeReceiptPath, 'utf-8'));
    }
  } catch (e) {
    log.warn('Failed to read runtime install receipt:', e);
  }
  return null;
}

function writeRuntimeReceipt(entry: RuntimeCatalogEntry, version: string): void {
  try {
    const receipt: RuntimeInstallReceipt = {
      sha256: entry.sha256,
      version,
      installedAt: new Date().toISOString(),
    };
    fs.writeFileSync(runtimeReceiptPath, JSON.stringify(receipt, null, 2), 'utf-8');
  } catch (e) {
    log.warn('Failed to write runtime install receipt:', e);
  }
}

/**
 * Fetch the runtime catalog JSON from the CDN.
 * Small file (~1KB), cached on Pages for 5min.
 */
function fetchRuntimeCatalog(catalogUrl: string): Promise<RuntimeCatalog> {
  return new Promise((resolve, reject) => {
    const doRequest = (reqUrl: string, redirectCount = 0) => {
      if (redirectCount > 5) {
        reject(new Error('Too many redirects fetching runtime catalog'));
        return;
      }
      const protocol = reqUrl.startsWith('https') ? https : http;
      protocol.get(reqUrl, (res) => {
        if (res.statusCode && res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
          res.resume();
          doRequest(res.headers.location, redirectCount + 1);
          return;
        }
        if (res.statusCode !== 200) {
          res.resume();
          reject(new Error(`HTTP ${res.statusCode} fetching runtime catalog`));
          return;
        }
        const chunks: Buffer[] = [];
        res.on('data', (chunk: Buffer) => chunks.push(chunk));
        res.on('end', () => {
          try {
            resolve(JSON.parse(Buffer.concat(chunks).toString('utf-8')));
          } catch (e) {
            reject(new Error(`Failed to parse runtime catalog: ${e}`));
          }
        });
        res.on('error', reject);
      }).on('error', reject);
    };
    doRequest(catalogUrl);
  });
}

function computeSha256(filePath: string): string {
  const hash = crypto.createHash('sha256');
  const data = fs.readFileSync(filePath);
  hash.update(data);
  return hash.digest('hex');
}

function getUserDataPythonExecutablePath(): string {
  return isWindows
    ? path.join(envPath, 'python.exe')
    : path.join(envPath, 'bin', 'python3');
}

function getInstalledPythonVersion(): string | null {
  try {
    if (fs.existsSync(pythonVersionPath)) {
      return fs.readFileSync(pythonVersionPath, 'utf-8').trim();
    }
  } catch (e) {
    lifecycleLog.warn('Failed to read installed Python version:', e);
  }
  return null;
}

function setInstalledPythonVersion(version: string): void {
  try {
    fs.writeFileSync(pythonVersionPath, version, 'utf-8');
  } catch (e) {
    lifecycleLog.warn('Failed to write installed Python version:', e);
  }
}

function resolveExternalResourceFilePath(...segments: string[]): string {
  const developmentCandidatePaths = app.isPackaged ? [] : [
    path.join(resPath, '..', 'src', 'root-of-app', ...segments),
  ];
  const candidatePaths = [
    ...developmentCandidatePaths,
    path.join(resPath, 'root-of-app', ...segments),
    path.join(resPath, ...segments),
    path.join(resPath, '..', 'src', 'root-of-app', ...segments),
  ];

  for (const candidatePath of candidatePaths) {
    if (fs.existsSync(candidatePath)) {
      return candidatePath;
    }
  }

  return candidatePaths[0];
}

function resolvePythonExecutablePath(): string {
  if (selectedPythonExecutablePath && fs.existsSync(selectedPythonExecutablePath)) {
    return selectedPythonExecutablePath;
  }
  if (isWindows) {
    const userDataExe = getUserDataPythonExecutablePath();
    if (fs.existsSync(userDataExe)) return userDataExe;
  } else {
    const userDataPy = getUserDataPythonExecutablePath();
    if (fs.existsSync(userDataPy)) return userDataPy;
  }
  return getPythonExecutablePath();
}

function getPipCommand(): PipCommand | null {
  const userDataPip = isWindows
    ? path.join(userDataPath, 'env', 'python.exe')
    : path.join(userDataPath, 'env', 'bin', 'pip3');
  const pipExecutable = fs.existsSync(userDataPip) ? userDataPip : getPipExecutablePath();
  if (!fs.existsSync(pipExecutable)) return null;
  return {
    command: pipExecutable,
    argsPrefix: isWindows ? ['-m', 'pip'] : [],
    cwd: getRuntimeRootFromExecutable(pipExecutable),
  };
}

// Getters
export function isServerLoaded(): boolean {
  return serverLoaded;
}

export function getPythonProcess(): ChildProcess | null {
  return pythonChildProcess;
}

export function getQuitToken(): string | null {
  return quitToken;
}

export function onQuitTokenAvailable(callback: (token: string) => void): () => void {
  if (quitToken) {
    queueMicrotask(() => callback(quitToken!));
    return () => {};
  }

  quitTokenListeners.add(callback);
  return () => {
    quitTokenListeners.delete(callback);
  };
}

function notifyQuitTokenAvailable(token: string): void {
  for (const listener of Array.from(quitTokenListeners)) {
    quitTokenListeners.delete(listener);
    listener(token);
  }
}

function broadcastBackendToken(token: string | null): void {
  try {
    for (const win of BrowserWindow.getAllWindows()) {
      const w = win as { isDestroyed?: () => boolean; webContents: { send: (channel: string, ...args: unknown[]) => void } };
      if (w.isDestroyed && w.isDestroyed()) continue;
      w.webContents.send(IPC_CHANNELS.BACKEND_TOKEN_CHANGED, token);
    }
  } catch (e) {
    log.error('Failed to broadcast backend token:', e);
  }
}

/** Broadcast an IPC event to all open windows (install events need to reach
 *  every window, not just the main window, so the install progress modal
 *  is visible everywhere). */
function broadcastInstallEvent(channel: string, ...args: unknown[]): void {
  try {
    for (const win of BrowserWindow.getAllWindows()) {
      const w = win as { isDestroyed?: () => boolean; webContents: { send: (channel: string, ...args: unknown[]) => void } };
      if (w.isDestroyed && w.isDestroyed()) continue;
      w.webContents.send(channel, ...args);
    }
  } catch (e) {
    log.error('Failed to broadcast install event:', e);
  }
}

// Send status update — broadcasts to all windows during installs, targets the
// current window for regular runtime status after the backend is loaded.
function sendStatusUpdate(message: string): void {
  try {
    broadcastInstallEvent(IPC_CHANNELS.SERVER_STATUS_UPDATE, message);
  } catch (e) {
    log.error('Failed to send status update:', e);
  }
}

// Send pip progress update to all windows
function sendPipProgress(progress: PipProgress): void {
  try {
    broadcastInstallEvent(IPC_CHANNELS.PIP_PROGRESS, progress);
  } catch (e) {
    log.error('Failed to send pip progress:', e);
  }
}

// Strip ANSI escape codes from text
// eslint-disable-next-line no-control-regex
const ANSI_REGEX = /[\u001b\u009b][[()#;?]*(?:[0-9]{1,4}(?:;[0-9]{0,4})*)?[0-9A-ORZcf-nqry=><~]/g;

function stripAnsi(text: string): string {
  return text.replace(ANSI_REGEX, '');
}

function bufferStartupStatusMessage(message: string): void {
  if (message.includes('Loaded from cache')) {
    pendingStartupStatusMessage = message;
  }
}

/**
 * Parse pip output lines to extract meaningful progress info.
 * pip outputs lines like:
 *   "Collecting networkx"
 *   "  Downloading networkx-3.1-py3-none-any.whl (2.1 MB)"
 *   "Requirement already satisfied: numpy in ./env/lib/..."
 *   "Installing collected packages: networkx, numpy, ..."
 *   "Successfully installed networkx-3.1 numpy-1.24.3 ..."
 */
function parsePipLine(line: string, seenPackages: Set<string>): PipProgress | null {
  const trimmed = line.trim();
  if (!trimmed) return null;

  // Use actual seen count as total — pip resolves transitive dependencies
  // so explicit package count is always an undercount
  const currentTotal = seenPackages.size;

  // "Collecting <package>"
  const collectingMatch = trimmed.match(/^Collecting\s+(\S+)/i);
  if (collectingMatch) {
    const pkgName = collectingMatch[1].replace(/[>=<!].*$/, '');
    seenPackages.add(pkgName.toLowerCase());
    return {
      packageName: pkgName,
      current: seenPackages.size,
      total: seenPackages.size,
      action: 'collecting',
    };
  }

  // "Downloading <package-file>"
  const downloadingMatch = trimmed.match(/^Downloading\s+(\S+)/i);
  if (downloadingMatch) {
    const fileName = downloadingMatch[1].split('/').pop() || downloadingMatch[1];
    // Extract package name from wheel/tarball filename (e.g., "networkx-3.1-py3-none-any.whl")
    const pkgName = fileName.replace(/[-_]\d+.*$/, '').replace(/[-_]/, '-');
    return {
      packageName: pkgName || fileName,
      current: seenPackages.size,
      total: currentTotal,
      action: 'downloading',
    };
  }

  // "Requirement already satisfied: <package>"
  const satisfiedMatch = trimmed.match(/^Requirement already satisfied:\s+(\S+)/i);
  if (satisfiedMatch) {
    const pkgName = satisfiedMatch[1].replace(/[>=<!].*$/, '');
    seenPackages.add(pkgName.toLowerCase());
    return {
      packageName: pkgName,
      current: seenPackages.size,
      total: seenPackages.size,
      action: 'satisfied',
    };
  }

  // "Installing collected packages: pkg1, pkg2, ..."
  if (trimmed.match(/^Installing collected packages:/i)) {
    return {
      packageName: '',
      current: currentTotal,
      total: currentTotal,
      action: 'installing',
    };
  }

  // "Successfully installed pkg1-ver pkg2-ver ..."
  if (trimmed.match(/^Successfully installed/i)) {
    return {
      packageName: '',
      current: currentTotal,
      total: currentTotal,
      action: 'complete',
    };
  }

  return null;
}

// Handle installer failure
function handleInstallerFailure(message: string, options?: { detail?: string; emitNetworkError?: boolean }): void {
  installInProgress = false;
  pythonSuccessInstall = false;
  waitingForInstallChoice = true;

  sendStatusUpdate(`ERROR: ${message}`);
  if (options?.detail) {
    sendStatusUpdate(options.detail);
  }

  if (options?.emitNetworkError) {
    try {
      broadcastInstallEvent(IPC_CHANNELS.INSTALLER_NETWORK_ERROR, {
        message,
        detail: options.detail || null,
      });
    } catch (e) {
      log.error("error", e);
    }
  }

  try {
    broadcastInstallEvent(IPC_CHANNELS.INSTALLER_AWAITING_CHOICE);
  } catch (e) {
    log.error("error", e);
  }
}

function estimateRequiredBytes(options: InstallOptions): number {
  let total = PACKAGE_SIZE_ESTIMATES_BYTES.python + PACKAGE_SIZE_ESTIMATES_BYTES.core;
  if (options.includeOCR) total += PACKAGE_SIZE_ESTIMATES_BYTES.ocr;
  if (options.includeLLM) total += PACKAGE_SIZE_ESTIMATES_BYTES.llm;
  if (options.includeVoice) total += PACKAGE_SIZE_ESTIMATES_BYTES.voice;
  return total;
}

function formatBytes(bytes: number): string {
  const gb = bytes / (1024 * 1024 * 1024);
  return `${gb.toFixed(1)} GB`;
}

async function checkDiskSpace(targetPath: string): Promise<number> {
  try {
    const dir = path.dirname(targetPath);
    if (!fs.existsSync(dir)) fs.mkdirSync(dir, { recursive: true });
    const statfs = (fs as any).statfs || (fs as any).statFS;
    if (typeof statfs === 'function') {
      const stats = await new Promise<any>((resolve, reject) => {
        statfs(dir, (err: Error | null, result: any) => {
          if (err) reject(err);
          else resolve(result);
        });
      });
      return stats.bavail * stats.bsize;
    }
  } catch {
    return Number.MAX_SAFE_INTEGER;
  }
  return Number.MAX_SAFE_INTEGER;
}

/** Returns why the modules cannot be loaded, or null when they can. */
async function findImportFailure(imports: string[]): Promise<string | null> {
  const pythonPath = resolvePythonExecutablePath();

  const script = imports.map(mod => `try:\n    import ${mod}\nexcept Exception as e:\n    print(f"FAIL:${mod}:{e}")`).join('\n');

  return new Promise((resolve) => {
    const verifyProcess = spawn(pythonPath, ['-c', script], { cwd: envPath });
    let output = '';
    verifyProcess.stdout.on('data', (data) => { output += data.toString(); });
    verifyProcess.stderr.on('data', (data) => { output += data.toString(); });
    verifyProcess.on('close', (code) => {
      if (code !== 0 || output.includes('FAIL:')) {
        log.error('Installation verification failed:', output);
        resolve(output.match(/FAIL:(.*)/)?.[1].trim() || output.trim() || `exit ${code}`);
      } else {
        resolve(null);
      }
    });
  });
}

// Extract tar.gz file
async function extractFile(src: string, dest: string): Promise<void> {
  await tar.x({
    file: src,
    cwd: dest,
    gzip: true,
  });

  // Move extracted contents to env path
  const extractedFolders = fs.readdirSync(dest);
  if (extractedFolders.length > 0) {
    const extractedPath = path.join(dest, extractedFolders[0]);
    await copyRecursive(extractedPath, envPath);
  }
}

// Recursive copy helper
async function copyRecursive(src: string, dest: string): Promise<void> {
  if (!fs.existsSync(dest)) {
    fs.mkdirSync(dest, { recursive: true });
  }

  const files = fs.readdirSync(src);
  for (const file of files) {
    const srcPath = path.join(src, file);
    const destPath = path.join(dest, file);
    const stat = fs.statSync(srcPath);

    if (stat.isDirectory()) {
      await copyRecursive(srcPath, destPath);
    } else {
      fs.copyFileSync(srcPath, destPath);
    }
  }
}

// Ping Python server to check if it's running
function pingPythonServer(callback: (running: boolean) => void): void {
  const options = {
    hostname: '127.0.0.1',
    port: PYTHON_BACKEND_PORT,
    path: '/health',
    method: 'GET',
    timeout: 3000,
  };

  const req = http.request(options, (res) => {
    res.resume();
    callback(res.statusCode === 200);
  });

  req.on('error', () => callback(false));
  req.on('timeout', () => { req.destroy(); callback(false); });
  req.end();
}

function startServerReadyPolling(): void {
  if (serverLoadCheckInterval) {
    clearTimeout(serverLoadCheckInterval);
    serverLoadCheckInterval = null;
  }

  function poll(): void {
    if (serverLoaded) {
      serverLoadCheckInterval = null;
      return;
    }

    pingPythonServer((running) => {
      if (serverLoaded) return;

      if (running) {
        serverLoaded = true;
        serverLoadCheckInterval = null;
        getMainWindow()?.webContents.send(IPC_CHANNELS.SERVER_LOAD, 'Python server running');
      } else {
        serverLoadCheckInterval = setTimeout(poll, 750);
      }
    });
  }

  serverLoadCheckInterval = setTimeout(poll, 750);
}

/**
 * Parse `netstat -ano` output for LISTENING owners of a port. Columns:
 * Proto, Local, Foreign, State, PID. TIME_WAIT ghosts report PID 0 (taskkill
 * would fail on it) and client connections to the port belong to the app, so
 * only LISTENING entries are returned.
 */
export function parseNetstatListeningPids(output: string): string[] {
  const pids: string[] = [];
  const lines = output.split('\n').filter((line) => line.trim());
  for (const line of lines) {
    const parts = line.trim().split(/\s+/);
    const state = parts[parts.length - 2];
    const pid = parts[parts.length - 1];
    if (state === 'LISTENING' && pid && /^\d+$/.test(pid) && pid !== '0') {
      pids.push(pid);
    }
  }
  return pids;
}

function killProcessesOnPort(port: number): void {
  try {
    let pids: string[] = [];

    if (isWindows) {
      try {
        const output = execSync(`netstat -ano | findstr :${port}`, {
          encoding: 'utf8',
          windowsHide: true,
        });
        pids = parseNetstatListeningPids(output);
      } catch {
      }
    } else {
      try {
        const output = execSync(`lsof -ti:${port}`, { encoding: 'utf8' }).trim();
        if (output) {
          pids = output.split('\n').filter((pid) => pid.trim());
        }
      } catch {
      }
    }

    if (pids.length === 0) {
      log.info(`No stale processes found using port ${port}`);
      return;
    }

    log.warn(
      `Found ${pids.length} stale process(es) using port ${port}: ${pids.join(', ')}. Killing...`
    );

    for (const pid of pids) {
      try {
        if (isWindows) {
          execSync(`taskkill /F /PID ${pid}`, { windowsHide: true });
        } else {
          process.kill(parseInt(pid, 10), 'SIGKILL');
        }
        log.info(`Killed stale process ${pid}`);
      } catch (e) {
        log.warn(`Failed to kill stale process ${pid}:`, e);
      }
    }
  } catch (e) {
    log.warn(`Failed to clean up processes on port ${port}:`, e);
  }
}

async function pythonFound(): Promise<boolean> {
  if (pythonChildProcess && pythonChildProcess.exitCode === null) {
    log.info('Python backend already running, skipping restart');
    return true;
  }

  log.info('Python found, starting backend...');

  killProcessesOnPort(PYTHON_BACKEND_PORT);

  if (isFirstTimeSetup) return false;

  const settings = loadSettings();
  let activeDictionaryTargetLanguage: string | undefined;
  const dictionaryTargetLanguagesEnv = JSON.stringify(settings.dictionaryTargetLanguages ?? {});
  const pythonExecutable = resolvePythonExecutablePath();
  const serverPath = resolveExternalResourceFilePath('server.py');

  const llmEnabled = settings.llmEnabled !== false;
  const ocrEnabled = settings.ocrEnabled !== false;

  const installedLanguageData = loadLangData();
  if (!settings.language) {
    log.info('No learning language selected; starting backend without an active language package.');
    sendStatusUpdate('Waiting for a learning language selection...');
  } else if (!installedLanguageData[settings.language]) {
    log.warn(`Language data is not installed for ${settings.language}; starting backend so the app can install it.`);
    sendStatusUpdate(`Language data is not installed for ${settings.language}. Install language data from Welcome or Settings.`);
  }

  activeDictionaryTargetLanguage = settings.dictionaryTargetLanguages?.[settings.language];

  pendingCriticalError = null;
  pendingStartupStatusMessage = null;
  const recentLogTail: string[] = [];
  const TAIL_MAX = 40;

  const pushTail = (line: string): void => {
    recentLogTail.push(line);
    if (recentLogTail.length > TAIL_MAX) recentLogTail.shift();
  };

  const V2_PREFIX = `${LOG_PATTERN_PREFIX}${LOG_PATTERN_VERSION}::`;
  const V1_PREFIX = LOG_PATTERN_PREFIX;
  const VALID_LEVELS = new Set<LogLevel>(['DEBUG', 'INFO', 'WARN', 'ERROR', 'FATAL']);

  const forwardStatusToRenderer = (message: string): void => {
    try {
      bufferStartupStatusMessage(message);
      getMainWindow()?.webContents.send(IPC_CHANNELS.SERVER_STATUS_UPDATE, message);
    } catch (e) {
      log.error("error", e);
    }
  };

  const handleV2Record = (level: LogLevel, module: string, msg: string): void => {
    const childName = module.startsWith('python.') ? module.slice('python.'.length) : module === 'python' ? 'core' : module;
    const child = pyLog.child(childName);
    switch (level) {
      case 'DEBUG': child.debug(msg); break;
      case 'INFO': child.info(msg); break;
      case 'WARN': child.warn(msg); break;
      case 'ERROR': child.error(msg); break;
      case 'FATAL': child.fatal(msg); break;
    }
    pushTail(`${level} [${module}] ${msg}`);
    if (module === 'ocr' || module.startsWith('ocr.')) {
      try {
        getMainWindow()?.webContents.send(IPC_CHANNELS.OCR_STATUS_UPDATE, msg);
      } catch (e) {
        log.error("error", e);
      }
    }
    forwardStatusToRenderer(msg);
  };

  const handleV1Record = (channel: string, message: string): void => {
    if (channel.startsWith('OCR')) {
      try {
        getMainWindow()?.webContents.send(IPC_CHANNELS.OCR_STATUS_UPDATE, message);
      } catch (e) {
        log.error("error", e);
      }
    }
    pushTail(`[${channel}] ${message}`);
    forwardStatusToRenderer(message);
  };

  const handleSTDOUT = (data: Buffer): void => {
    const text = data.toString('utf8');
    const lines = text.split(/\r?\n/).filter(l => l.trim().length > 0);
    for (const line of lines) {
      const quitTokenMatch = line.match(/::QUIT_TOKEN::([a-f0-9]+)/);
      if (quitTokenMatch) {
        quitToken = quitTokenMatch[1];
        notifyQuitTokenAvailable(quitToken);
        broadcastBackendToken(quitToken);
        continue;
      }
      if (line.startsWith(V2_PREFIX)) {
        const parts = line.substring(V2_PREFIX.length).split('::');
        if (parts.length >= 4) {
          const level = parts[0] as LogLevel;
          const module = parts[1];
          const msg = parts.slice(3).join('::');
          if (VALID_LEVELS.has(level)) {
            handleV2Record(level, module, msg);
            continue;
          }
        }
      }
      if (line.startsWith(V1_PREFIX)) {
        const parts = line.substring(V1_PREFIX.length).split('::');
        if (parts.length >= 3) {
          handleV1Record(parts[0], parts.slice(2).join('::'));
          continue;
        }
      }
      pyLog.info(line);
      pushTail(line);
      forwardStatusToRenderer(line);
    }
  };

  const handleSTDERR = (data: Buffer): void => {
    const text = data.toString('utf8');
    const lines = text.split(/\r?\n/).filter(l => l.trim().length > 0);
    for (const line of lines) {
      pyLog.warn(`stderr: ${line}`);
      pushTail(`stderr: ${line}`);
    }
    try {
      getMainWindow()?.webContents.send(IPC_CHANNELS.SERVER_STATUS_UPDATE, 'stderr: ' + text);
    } catch (e) {
      log.error("error", e);
    }
  };

  let startedProcess: ChildProcess | null = null;
  const handleClose = (code: number | null, signal: NodeJS.Signals | null): void => {
    lifecycleLog.info(`python exited code=${code ?? 'null'} signal=${signal ?? 'null'}`);
    const wasPlanned = startedProcess ? plannedBackendShutdowns.delete(startedProcess) : false;
    const shouldRestart = startedProcess !== null && backendRestartAfterExit === startedProcess;

    if (pythonChildProcess === startedProcess) {
      pythonChildProcess = null;
      serverLoaded = false;
      quitToken = null;
      broadcastBackendToken(null);
      if (serverLoadCheckInterval) {
        clearTimeout(serverLoadCheckInterval);
        serverLoadCheckInterval = null;
      }
    }

    if (wasPlanned) {
      lifecycleLog.info('Python backend stopped for a requested shutdown');
    } else {
      const errorMsg = buildCrashSummary(code, signal, recentLogTail);
      lifecycleLog.error(errorMsg);
      pendingCriticalError = errorMsg;
      getMainWindow()?.webContents.send(
        IPC_CHANNELS.SERVER_CRITICAL_ERROR,
        errorMsg
      );
    }

    if (shouldRestart) {
      backendRestartAfterExit = null;
      void pythonFound();
    }
  };

  const args = [
    serverPath,
    settings.language || 'und',
    resPath,
    llmEnabled ? 'true' : 'false',
    ocrEnabled ? 'true' : 'false',
    userDataPath,
    getLanguageDataRoot(),
  ];

  // The backend binds to loopback by default. Only expose it on all
  // interfaces (LAN) when the user explicitly enables tethered serving.
  const backendHost = settings.tetheredServerEnabled ? '0.0.0.0' : '127.0.0.1';
  args.push('--host', backendHost);

  if (isWindows) {
    // Use exec() on Windows — running through cmd.exe ensures proper
    // environment setup (PATH, DLL search paths) for native Python
    // modules (onnxruntime, OpenCV, paddlepaddle). spawn() breaks
    // DLL resolution for these modules in packaged builds.
    const command = [
      `"${pythonExecutable}"`,
      ...args.map(a => a.includes(' ') ? `"${a}"` : a),
    ].join(' ');

    pythonChildProcess = exec(command, {
      env: {
        ...process.env,
        MLEARN_DICTIONARY_TARGET_LANGUAGES_JSON: dictionaryTargetLanguagesEnv,
        ...(activeDictionaryTargetLanguage ? { MLEARN_DICTIONARY_TARGET_LANGUAGE: activeDictionaryTargetLanguage } : {}),
      },
    });
  } else {
    // Raise the per-process FD limit before exec-ing Python.
    // ML libs (torch, transformers, ONNX) open thousands of files;
    // the macOS default (256 for GUI apps) is far too low.
    const quotedArgs = args.map(a => `'${a.replace(/'/g, "'\\''")}'`).join(' ');
    pythonChildProcess = spawn('/bin/sh', [
      '-c',
      `ulimit -n 65536 2>/dev/null; exec env '${pythonExecutable}' ${quotedArgs}`,
    ], {
      env: {
        ...process.env,
        MLEARN_DICTIONARY_TARGET_LANGUAGES_JSON: dictionaryTargetLanguagesEnv,
        ...(activeDictionaryTargetLanguage ? { MLEARN_DICTIONARY_TARGET_LANGUAGE: activeDictionaryTargetLanguage } : {}),
      },
    });
  }

  startedProcess = pythonChildProcess;

  startServerReadyPolling();

  pythonChildProcess.stdout?.on('data', handleSTDOUT);
  pythonChildProcess.stderr?.on('data', handleSTDERR);
  pythonChildProcess.on('close', handleClose);
  return true;
}

// Find Python installation
function verifyPythonExecutable(pythonPath: string): Promise<boolean> {
  return new Promise((resolve) => {
    const check = spawn(pythonPath, ['--version'], { timeout: 5000 });
    let timedOut = false;
    const timer = setTimeout(() => {
      timedOut = true;
      check.kill('SIGKILL');
      resolve(false);
    }, 5000);
    check.on('error', () => {
      clearTimeout(timer);
      resolve(false);
    });
    check.on('close', (code) => {
      clearTimeout(timer);
      if (!timedOut && code === 0) {
        resolve(true);
      } else {
        resolve(false);
      }
    });
  });
}

/**
 * Reconcile pip packages for currently-enabled components into the existing
 * Python env. Called on startup when a healthy runtime already exists (e.g.
 * after the user toggles a component on and restarts). pip is idempotent —
 * already-installed packages are skipped near-instantly — so this is safe to
 * run on every startup and only installs what's actually missing.
 */
async function reconcileComponentPackages(): Promise<void> {
  const pipCommand = getPipCommand();
  if (!pipCommand) return;

  const settings = loadSettings();
  const options: InstallOptions = {
    includeLLM: settings.llmEnabled ?? DEFAULT_SETTINGS.llmEnabled,
    includeOCR: settings.ocrEnabled ?? DEFAULT_SETTINGS.ocrEnabled,
    includeVoice: settings.voiceEnabled ?? DEFAULT_SETTINGS.voiceEnabled,
  };

  const groups = buildPipGroups(options, loadLangData());

  log.info(`Reconciling component packages: ${groups.map((group) => group.module).join(', ')}`);
  // Emit INSTALL_STARTED so the install progress modal appears
  broadcastInstallEvent(IPC_CHANNELS.INSTALL_STARTED, options);
  sendStatusUpdate('Installing component packages...');

  try {
    const failures = await installPipGroups(pipCommand, groups, {
      onOutput: (text, isError) => {
        if (!isError && text.trim()) sendStatusUpdate(text.trim());
      },
    });
    if (failures.length > 0) {
      const message = describePipFailures(failures);
      log.warn(message);
      broadcastInstallEvent(IPC_CHANNELS.INSTALLER_NETWORK_ERROR, { message, detail: null });
    }
  } finally {
    sendStatusUpdate('Starting Python backend...');
    // The backend starts whether or not every module could be installed, so the
    // install progress modal has to be dismissed in both cases.
    broadcastInstallEvent(IPC_CHANNELS.SUCCESSFUL_INSTALL, true);
  }
}

export async function findPython(): Promise<boolean> {
  log.info('Finding Python...');

  const possibilities = getPythonExecutableCandidates();

  for (const pythonPath of possibilities) {
    if (fs.existsSync(pythonPath)) {
      const healthy = await verifyPythonExecutable(pythonPath);
      if (healthy) {
        log.info('Python found and healthy at:', pythonPath);
        selectedPythonExecutablePath = pythonPath;

        // UserData Python persists across binary updates. Existing profiles should
        // keep using a healthy runtime instead of being sent back through onboarding.
        if (pythonPath.startsWith(userDataPath)) {
          const installedVersion = getInstalledPythonVersion();
          const currentVersion = app.getVersion();
          if (installedVersion !== currentVersion) {
            if (hasSettingsFile()) {
              log.info(`Python was installed with version ${installedVersion ?? 'unknown'}, current app version is ${currentVersion}. Reusing healthy runtime for existing profile.`);
              setInstalledPythonVersion(currentVersion);
            } else {
              log.info(`Python was installed with version ${installedVersion ?? 'unknown'}, current app version is ${currentVersion}. Showing installer for update/reinstall.`);
              try { fs.unlinkSync(pythonVersionPath); } catch {}
              waitingForInstallChoice = true;
              isFirstTimeSetup = true;
              sendStatusUpdate('Select the components you want and click Install to continue.');
              try {
                getCurrentWindow()?.webContents.send(IPC_CHANNELS.INSTALLER_AWAITING_CHOICE);
              } catch (e) {
                log.error('error', e);
              }
              return false;
            }
          }
        }

        waitingForInstallChoice = false;
        isFirstTimeSetup = false;
        pythonSuccessInstall = true;

        // Install pip packages for any components enabled since the last install.
        // Non-fatal: the backend still starts if this fails.
        try {
          await reconcileComponentPackages();
        } catch (e) {
          log.warn('Component package reconciliation failed:', e);
        }

        return await pythonFound();
      }
      log.warn('Python binary exists but is not healthy:', pythonPath);
    }
  }

  log.info('Python not found, starting installer...');
  waitingForInstallChoice = true;
  isFirstTimeSetup = true;

  sendStatusUpdate('Select the components you want and click Install to continue.');
  try {
    getCurrentWindow()?.webContents.send(IPC_CHANNELS.INSTALLER_AWAITING_CHOICE);
  } catch (e) {
    log.error("error", e);
  }

  return false;
}

async function installPackages(
  run: number,
  groups: PipGroup[],
  catalogEntry: RuntimeCatalogEntry,
  catalogVersion: string,
): Promise<void> {
  const pipCommand = getPipCommand();
  if (!pipCommand) throw new Error('The installed Python runtime does not contain pip');

  const seenPackages = new Set<string>();
  let pipOutputBuffer = '';

  const processPipLines = (raw: string, isError: boolean): void => {
    const cleaned = stripAnsi(raw);
    // Buffer partial lines — pip can chunk output mid-line
    pipOutputBuffer += cleaned;
    const lines = pipOutputBuffer.split(/\r?\n/);
    // Keep last element as buffer (may be incomplete)
    pipOutputBuffer = lines.pop() || '';

    for (const line of lines) {
      const trimmed = line.trim();
      if (!trimmed) continue;

      // Skip pure progress bar lines (━, █, etc.)
      if (/^[━╺╸█░▓▒─\s]+$/.test(trimmed)) continue;
      // pip recommends its own update on stderr; that is not an error
      if (trimmed.startsWith('[notice]')) continue;

      if (isError) {
        // Filter out pip's non-error stderr (e.g. deprecation warnings, "already satisfied" notices)
        const lower = trimmed.toLowerCase();
        if (lower.includes('warning') && !lower.includes('error')) {
          sendStatusUpdate(trimmed);
          continue;
        }
        sendStatusUpdate(`ERROR: ${trimmed}`);
      } else {
        sendStatusUpdate(trimmed);
      }

      const progress = parsePipLine(trimmed, seenPackages);
      if (progress) {
        sendPipProgress(progress);
      }
    }
  };

  const failures = await installPipGroups(pipCommand, groups, {
    onOutput: processPipLines,
    onProcess: (pipProcess) => { activePipProcess = pipProcess; },
    isCancelled: () => run !== installRun,
  });
  if (run !== installRun) return;

  const hasFailed = (module: PythonModule): boolean => failures.some((failure) => failure.module === module);
  const verify = async (module: PythonModule, imports: string[]): Promise<void> => {
    if (hasFailed(module) || !groups.some((group) => group.module === module)) return;
    const reason = await findImportFailure(imports);
    if (reason !== null) failures.push({ module, reason });
  };
  sendStatusUpdate('Verifying installation...');
  await verify('core', ['fastapi', 'uvicorn']);
  await verify('llm', ['torch', 'transformers']);
  if (run !== installRun) return;
  installInProgress = false;

  if (hasFailed('core')) {
    const reason = describePipFailures(failures);
    log.error(reason);
    handleInstallerFailure(reason, { emitNetworkError: true });
    return;
  }

  log.info('Installation complete');
  pythonSuccessInstall = true;
  writeRuntimeReceipt(catalogEntry, catalogVersion);
  setInstalledPythonVersion(app.getVersion());
  sendStatusUpdate('Installation complete');
  if (failures.length > 0) {
    log.error(describePipFailures(failures));
    broadcastInstallEvent(IPC_CHANNELS.INSTALLER_NETWORK_ERROR, { message: describePipFailures(failures), detail: null });
  }
  await pythonFound();
}

// Start Python installation
export async function startPythonInstall(options: InstallOptions): Promise<void> {
  if (installInProgress) {
    log.warn('Installation already in progress');
    return;
  }

  const requiredBytes = estimateRequiredBytes(options);
  const availableBytes = await checkDiskSpace(envPath);
  const bufferMultiplier = 1.2;
  if (availableBytes < requiredBytes * bufferMultiplier) {
    handleInstallerFailure('Not enough disk space', {
      detail: `Need ${formatBytes(requiredBytes * bufferMultiplier)}, have ${formatBytes(availableBytes)}`,
      emitNetworkError: true,
    });
    return;
  }

  const run = ++installRun;
  pendingInstallOptions = options;
  waitingForInstallChoice = false;
  isFirstTimeSetup = false;
  installInProgress = true;
  pythonSuccessInstall = false;
  selectedPythonExecutablePath = null;

  const selectedComponents = ['Python runtime'];
  if (options.includeLLM) selectedComponents.push('Local language model support');
  if (options.includeOCR) selectedComponents.push('OCR reader support');
  if (options.includeVoice) selectedComponents.push('Voice & TTS support');
  log.info('Installing:', selectedComponents.join(', '));

  try {
    broadcastInstallEvent(IPC_CHANNELS.INSTALL_STARTED, options);
  } catch (e) {
    log.error("error", e);
  }

  sendStatusUpdate('Resolving Python runtime...');

  const pipGroups = buildPipGroups(options, loadLangData());
  log.info('Pip packages:', pipGroups.map((group) => `${group.module}: ${group.requirements.join(', ')}`).join('; '));

  // Fetch runtime catalog and resolve the target-specific archive entry
  let catalogEntry: RuntimeCatalogEntry;
  let catalogVersion: string;
  try {
    const runtimeCatalogUrl = loadSettings().runtimeCatalogUrl?.trim() || DEFAULT_RUNTIME_CATALOG_URL;
    let catalog: RuntimeCatalog;
    try {
      catalog = await fetchRuntimeCatalog(runtimeCatalogUrl);
    } catch (primaryError) {
      log.warn('Runtime catalog unavailable, probing mirrors:', primaryError);
      const mirrored = await probeMirrorCatalog(runtimeCatalogUrl, loadSettings().catalogMirrorDomain, fetchRuntimeCatalog);
      if (!mirrored) {
        throw primaryError;
      }
      catalog = mirrored;
    }
    catalogVersion = catalog.version;
    const target = getRuntimeTarget();
    const entry = catalog.runtimes[target];
    if (!entry) {
      throw new Error(`No runtime available for target ${target}`);
    }
    catalogEntry = entry;
    log.info(`Runtime catalog: ${catalogVersion}, target ${target}, sha256 ${entry.sha256.slice(0, 12)}`);
  } catch (error) {
    handleInstallerFailure('Failed to resolve Python runtime', {
      detail: error instanceof Error ? error.message : 'Unknown error',
      emitNetworkError: true,
    });
    return;
  }

  // Cache check: if the receipt sha256 matches the catalog, skip the download
  const receipt = readRuntimeReceipt();
  const cacheHit = receipt && receipt.sha256 === catalogEntry.sha256;

  try {
    if (cacheHit) {
      log.info('Runtime archive cached (sha256 matches receipt), skipping download');
      sendStatusUpdate('Using cached runtime...');
    } else {
      // Clean up previous installation attempts
      try {
        if (fs.existsSync(downloadPath)) fs.unlinkSync(downloadPath);
        if (fs.existsSync(envPath)) fs.rmSync(envPath, { recursive: true, force: true });
      } catch (e) {
        log.warn('Cleanup failed:', e);
      }

      sendStatusUpdate('Downloading Python...');
      await downloadFileWithProgress(catalogEntry.url, downloadPath, (progress) => {
        const percent = progress.expectedBytes > 0
          ? Math.round(progress.progress * 100)
          : 0;
        if (run === installRun) sendStatusUpdate(`Downloading Python... ${percent}%`);
      });
      if (run !== installRun) return;

      // Verify sha256 integrity
      const actualSha = computeSha256(downloadPath);
      if (actualSha !== catalogEntry.sha256) {
        try { fs.unlinkSync(downloadPath); } catch {}
        handleInstallerFailure('Runtime integrity check failed', {
          detail: `sha256 mismatch: expected ${catalogEntry.sha256.slice(0, 12)}, got ${actualSha.slice(0, 12)}`,
          emitNetworkError: true,
        });
        return;
      }
      log.info('Runtime sha256 verified');
    }

    sendStatusUpdate('Download complete, extracting...');

    try {
      fs.mkdirSync(extractPath, { recursive: true });
      await extractFile(downloadPath, extractPath);
      if (run !== installRun) return;
      selectedPythonExecutablePath = getUserDataPythonExecutablePath();
      sendStatusUpdate('Extraction complete, installing libraries...');

      void installPackages(run, pipGroups, catalogEntry, catalogVersion).catch((error) => {
        log.error('Package installation failed:', error);
        handleInstallerFailure('Installation failed', {
          detail: error instanceof Error ? error.message : 'Unknown error',
          emitNetworkError: true,
        });
      });
    } catch (error) {
      log.error('Extraction/installation failed:', error);
      handleInstallerFailure('Installation failed', {
        detail: error instanceof Error ? error.message : 'Unknown error',
        emitNetworkError: true,
      });
    }
  } catch (error) {
    log.error('Download failed:', error);
    if (run !== installRun) return;
    handleInstallerFailure('Download failed', {
      detail: error instanceof Error ? error.message : 'Unknown error',
      emitNetworkError: true,
    });
  }
}

// Terminate Python backend
export function terminatePythonBackend(): void {
  if (!pythonChildProcess) return;
  const processToTerminate = pythonChildProcess;
  plannedBackendShutdowns.add(processToTerminate);

  if (isWindows) {
    // The process is the command prompt that runs Python. Ending only that leaves
    // Python running, and a restart would wait forever for it to close.
    try {
      execSync(`taskkill /PID ${processToTerminate.pid} /T /F`, { windowsHide: true });
    } catch (e) {
      log.warn('Failed to stop python:', e);
    }
    return;
  }

  // Try graceful shutdown
  try {
    processToTerminate.kill('SIGINT');
  } catch (e) {
    log.warn('Failed to SIGINT python:', e);
  }

  // Send quit request to server
  const options = {
    hostname: '127.0.0.1',
    port: PYTHON_BACKEND_PORT,
    path: '/quit',
    method: 'POST',
    headers: quitToken ? { 'x-quit-token': quitToken } : {},
    timeout: 2000,
  };

  const req = http.request(options, (res) => { res.resume(); });
  req.on('error', () => { /* ignore */ });
  req.on('timeout', () => { req.destroy(); });
  req.end();

  // Force kill after timeout
  setTimeout(() => {
    if (!processToTerminate.killed) {
      try { processToTerminate.kill('SIGTERM'); } catch (e) {
        log.error("error", e);
      }
    }
    setTimeout(() => {
      if (!processToTerminate.killed) {
        try { processToTerminate.kill('SIGKILL'); } catch (e) {
          log.error("error", e);
        }
      }
    }, 400);
  }, 400);
}

// Restart the Python backend without relaunching Electron
export function restartPythonBackend(): void {
  log.info('Restarting Python backend...');
  
  // Reset state
  serverLoaded = false;
  if (serverLoadCheckInterval) {
    clearTimeout(serverLoadCheckInterval);
    serverLoadCheckInterval = null;
  }
  
  if (!pythonChildProcess) {
    void pythonFound();
    return;
  }

  backendRestartAfterExit = pythonChildProcess;
  terminatePythonBackend();
}

// Setup IPC handlers
export function setupPythonBackendIPC(): void {
  ipcMain.on(IPC_CHANNELS.IS_SUCCESSFUL_INSTALL, (event) => {
    event.reply(IPC_CHANNELS.SUCCESSFUL_INSTALL, pythonSuccessInstall);
  });

  ipcMain.on(IPC_CHANNELS.IS_LOADED, (event) => {
    if (serverLoaded) {
      event.reply(IPC_CHANNELS.SERVER_LOAD, 'Python server running');
    }

    if (pendingStartupStatusMessage) {
      event.sender.send(IPC_CHANNELS.SERVER_STATUS_UPDATE, pendingStartupStatusMessage);
      pendingStartupStatusMessage = null;
    }

    if (!serverLoaded && pendingCriticalError) {
      // Re-send buffered critical error
      event.sender.send(IPC_CHANNELS.SERVER_CRITICAL_ERROR, pendingCriticalError);
    }

    if (!serverLoaded && waitingForInstallChoice) {
      event.sender.send(IPC_CHANNELS.INSTALLER_AWAITING_CHOICE);
    }
  });

  ipcMain.on(IPC_CHANNELS.START_INSTALL, async (_event, rawOptions) => {
    const options = rawOptions && typeof rawOptions === 'object' ? rawOptions : {};
    await startPythonInstall({
      includeLLM: options.includeLLM ?? true,
      includeOCR: options.includeOCR ?? true,
      includeVoice: options.includeVoice ?? true,
    });
  });

  ipcMain.on(IPC_CHANNELS.CANCEL_INSTALL, () => {
    installRun += 1;
    if (activePipProcess) {
      activePipProcess.kill('SIGTERM');
      activePipProcess = null;
    }
    installInProgress = false;
    waitingForInstallChoice = true;
    sendStatusUpdate('Installation cancelled');
    try {
      getCurrentWindow()?.webContents.send(IPC_CHANNELS.INSTALLER_AWAITING_CHOICE);
    } catch (e) {
      log.error("error", e);
    }
  });

  ipcMain.on(IPC_CHANNELS.INSTALLER_STATE_REQUEST, (event) => {
    event.reply(IPC_CHANNELS.INSTALLER_STATE, {
      waiting: waitingForInstallChoice,
      inProgress: installInProgress,
      success: pythonSuccessInstall,
      options: pendingInstallOptions,
      voiceUnavailable: !isTorchAvailable,
    } as InstallerState);
  });

  ipcMain.on(IPC_CHANNELS.RESTART_BACKEND, () => {
    restartPythonBackend();
  });

  ipcMain.on(IPC_CHANNELS.GET_BACKEND_TOKEN, (event) => {
    event.reply(IPC_CHANNELS.BACKEND_TOKEN_CHANGED, quitToken);
  });
}

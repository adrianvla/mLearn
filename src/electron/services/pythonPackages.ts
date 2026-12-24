/**
 * Python packages: which ones each module needs, and installing them with pip.
 */

import fs from 'fs';
import path from 'path';
import { spawn, type ChildProcess } from 'child_process';
import type { InstallOptions, LanguageDataMap, PipRequirementsConfig } from '../../shared/types';
import { getLanguagePythonRequirementsForInstall } from '../../shared/languageFeatures';
import { getLogger } from '../../shared/utils/logger';
import { isWindows } from '../utils/platform';
import { readResourceFile, type PipCommand } from './pythonRuntimePaths';

const log = getLogger('electron.pythonPackages');

// The packages as they were when v2.9.11 was published, so that a later release of
// one of the many unpinned packages cannot break an app that did not change.
const PACKAGES_UPLOADED_BEFORE = '2026-08-14T00:00:00Z';
const FIRST_PIP_WITH_UPLOAD_DATE = 26;

const isAppleSilicon = process.platform === 'darwin' && process.arch === 'arm64';

// torch has no build for Intel Macs since version 2.3, and Voice cannot run without it.
export const isTorchAvailable = !(process.platform === 'darwin' && process.arch === 'x64');

export type PythonModule = 'core' | 'language' | 'ocr' | 'llm' | 'voice';

export interface PipGroup {
  module: PythonModule;
  requirements: string[];
}

export interface PipFailure {
  module: PythonModule;
  reason: string;
}

interface PipCallbacks {
  onOutput?: (text: string, isError: boolean) => void;
  onProcess?: (process: ChildProcess | null) => void;
  isCancelled?: () => boolean;
}

// Published language packages name these packages, but they have no ready-made build
// for any system. The replacement provides the same Python module.
const READY_MADE_BUILDS: Readonly<Record<string, string>> = {
  // pyopenjtalk-prebuilt is built for numpy 1 and does not load with the numpy this app uses.
  pyopenjtalk: 'pyopenjtalk-plus',
  // The last version with a build for Intel Macs.
  ...(isTorchAvailable ? {} : { 'paddlepaddle==3.2.2': 'paddlepaddle==3.0.0' }),
};

const PACKAGES_THAT_NEED_TORCH = new Set(['manga-ocr']);

const MODULE_NAMES: Readonly<Record<PythonModule, string>> = {
  core: 'Python backend',
  language: 'Language support',
  ocr: 'OCR reader support',
  llm: 'Local language model support',
  voice: 'Voice & TTS support',
};

const NO_MODULES: InstallOptions = { includeLLM: false, includeOCR: false, includeVoice: false };

// Load pip requirements config
export function loadPipRequirementsConfig(): PipRequirementsConfig {
  try {
    const data = readResourceFile('pip_requirements.json');
    return JSON.parse(data);
  } catch (e) {
    log.error('Failed to load pip requirements config:', e);
    return {
      core: [
        'pip',
        'uvicorn==0.41.0',
        'fastapi==0.129.2',
        'pydantic==2.12.5',
        'beautifulsoup4==4.14.3',
        'pillow==12.1.1',
        'numpy==2.4.2',
        'python-multipart==0.0.22',
        'setuptools',
        'wheel',
        'websockets==16.0',
      ],
      ocr: [],
      llm: ['torch==2.10.0', 'transformers==5.12.1', 'sentencepiece==0.2.1'],
      voice: ['torch==2.10.0', 'torchaudio==2.10.0', 'faster_whisper==1.2.1', 'kokoro==0.9.4', 'soundfile==0.13.1', 'silero-vad', 'onnxruntime==1.24.2'],
      'qwen3-tts': ['mlx==0.31.1', 'mlx-metal==0.31.1', 'mlx-lm==0.31.2', 'mlx-audio==0.4.4', 'transformers==5.12.1', 'tokenizers==0.22.1', 'huggingface-hub==1.21.0', 'soundfile==0.13.1'],
      'mlx-stt': ['sentencepiece==0.2.1'],
    };
  }
}

/** One group per module, core first, so that a module that fails cannot take the others with it. */
export function buildPipGroups(
  options: InstallOptions,
  langData: LanguageDataMap,
  config: PipRequirementsConfig = loadPipRequirementsConfig(),
): PipGroup[] {
  const languageCore = getLanguagePythonRequirementsForInstall(langData, NO_MODULES);
  const languageModule = (selected: Partial<InstallOptions>): string[] => (
    getLanguagePythonRequirementsForInstall(langData, { ...NO_MODULES, ...selected })
      .filter((requirement) => !languageCore.includes(requirement))
  );

  const groups: PipGroup[] = [
    { module: 'core', requirements: config.core },
    { module: 'language', requirements: languageCore },
  ];
  if (options.includeOCR) {
    groups.push({ module: 'ocr', requirements: [...config.ocr, ...languageModule({ includeOCR: true })] });
  }
  if (options.includeLLM && isTorchAvailable) {
    groups.push({ module: 'llm', requirements: [...config.llm, ...languageModule({ includeLLM: true })] });
  }
  if (options.includeVoice && isTorchAvailable) {
    groups.push({
      module: 'voice',
      requirements: [
        ...(config.voice ?? []),
        ...(config['qwen3-tts'] ?? []).filter((requirement) => isAppleSilicon || !/^mlx\b/.test(requirement)),
        ...(isAppleSilicon ? config['mlx-stt'] ?? [] : []),
        ...languageModule({ includeVoice: true }),
      ],
    });
  }
  return groups
    .map(({ module, requirements }) => ({
      module,
      requirements: requirements
        .filter((requirement) => isTorchAvailable || !PACKAGES_THAT_NEED_TORCH.has(requirement))
        .map((requirement) => READY_MADE_BUILDS[requirement] ?? requirement),
    }))
    .filter((group) => group.requirements.length > 0);
}

function getSitePackagesDir(runtimeRoot: string): string | null {
  if (isWindows) return path.join(runtimeRoot, 'Lib', 'site-packages');
  const libDir = path.join(runtimeRoot, 'lib');
  if (!fs.existsSync(libDir)) return null;
  const pythonDir = fs.readdirSync(libDir).find((name) => /^python3\.\d+$/.test(name));
  return pythonDir ? path.join(libDir, pythonDir, 'site-packages') : null;
}

/** pip downloads a package given as a web address again on every call, even when it is installed. */
function isInstalledWebPackage(requirement: string, sitePackagesDir: string | null): boolean {
  const wheel = requirement.match(/^https?:\/\/.*\/([^/-]+-[^/-]+)-[^/]*\.whl$/);
  // pip writes RECORD last, so it is missing when an installation was interrupted.
  return Boolean(wheel && sitePackagesDir && fs.existsSync(path.join(sitePackagesDir, `${wheel[1]}.dist-info`, 'RECORD')));
}

function getUploadDateArgs(sitePackagesDir: string | null): string[] {
  if (!sitePackagesDir || !fs.existsSync(sitePackagesDir)) return [];
  const majorVersions = fs.readdirSync(sitePackagesDir)
    .map((name) => Number(name.match(/^pip-(\d+)\..*\.dist-info$/)?.[1] ?? 0));
  return Math.max(0, ...majorVersions) >= FIRST_PIP_WITH_UPLOAD_DATE
    ? ['--uploaded-prior-to', PACKAGES_UPLOADED_BEFORE]
    : [];
}

function runPip(command: PipCommand, packageArgs: string[], callbacks: PipCallbacks): Promise<string | null> {
  return new Promise((resolve) => {
    const pipProcess = spawn(command.command, [...command.argsPrefix, 'install', ...packageArgs], {
      cwd: command.cwd,
    });
    callbacks.onProcess?.(pipProcess);

    let errorOutput = '';
    pipProcess.stdout?.on('data', (data) => {
      log.info('pip:', data.toString());
      callbacks.onOutput?.(data.toString(), false);
    });
    pipProcess.stderr?.on('data', (data) => {
      log.warn('pip:', data.toString());
      errorOutput += data.toString();
      callbacks.onOutput?.(data.toString(), true);
    });
    pipProcess.on('error', (error) => resolve(error.message));
    pipProcess.on('close', (code) => {
      callbacks.onProcess?.(null);
      if (code === 0) {
        resolve(null);
        return;
      }
      const lastError = errorOutput.split(/\r?\n/).filter((line) => /^\s*error:/i.test(line)).pop();
      resolve(lastError?.trim().replace(/^error:\s*/i, '') || `pip exited with code ${code}`);
    });
  });
}

/**
 * Install the groups one after the other and return the ones that failed.
 * Each call repeats what is already installed, so that a later module cannot
 * replace a version an earlier one needs.
 */
export async function installPipGroups(
  command: PipCommand,
  groups: PipGroup[],
  callbacks: PipCallbacks = {},
): Promise<PipFailure[]> {
  const failures: PipFailure[] = [];
  const sitePackagesDir = getSitePackagesDir(command.cwd);
  let installed: string[] = [];
  for (const group of groups) {
    if (callbacks.isCancelled?.()) break;
    const missing = group.requirements.filter((requirement) => !isInstalledWebPackage(requirement, sitePackagesDir));
    const requirements = [...new Set([...installed, ...missing])];
    const reason = await runPip(command, [...getUploadDateArgs(sitePackagesDir), ...requirements], callbacks);
    if (reason === null) {
      installed = requirements;
      continue;
    }
    failures.push({ module: group.module, reason });
    if (group.module === 'core') break;
  }
  return failures;
}

export function describePipFailures(failures: PipFailure[]): string {
  return failures
    .map(({ module, reason }) => `${MODULE_NAMES[module]} could not be installed: ${reason}`)
    .join('\n');
}

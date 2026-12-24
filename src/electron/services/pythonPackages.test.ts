import fs from 'fs';
import path from 'path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { LanguageDataMap } from '../../shared/types';
import { createTempDir } from '../../../test/helpers/tempDir';

const mockSpawn = vi.fn();
vi.mock('child_process', () => ({ spawn: mockSpawn }));
vi.mock('../utils/platform', () => ({ isPackaged: true, isWindows: false }));

const CONFIG = {
  core: ['core-one'],
  ocr: [],
  llm: ['llm-one'],
  voice: ['voice-one'],
};
const LANGUAGES: LanguageDataMap = {
  aa: {
    name: 'Alpha',
    runtime: { python: { packagesByComponent: { core: ['aa-core'], ocr: ['aa-ocr'], voice: ['aa-voice'] } } },
  },
};
const ALL_MODULES = { includeLLM: true, includeOCR: true, includeVoice: true };
const SHIPPED_REQUIREMENTS = JSON.parse(fs.readFileSync(path.join(process.cwd(), 'src/root-of-app/pip_requirements.json'), 'utf-8'));
const WEB_PACKAGE = 'https://github.com/explosion/spacy-models/releases/download/es_core_news_sm-3.8.0/es_core_news_sm-3.8.0-py3-none-any.whl';
const COMMAND = { command: '/runtime/bin/pip3', argsPrefix: [], cwd: '/runtime' };

function makePip(exitCode: number | null, stderr = '') {
  return {
    stdout: { on: vi.fn() },
    stderr: { on: vi.fn((_event: string, handler: (data: Buffer) => void) => { if (stderr) handler(Buffer.from(stderr)); }) },
    on: vi.fn((event: string, handler: (code: number | null) => void) => {
      if (event === 'close') queueMicrotask(() => handler(exitCode));
    }),
  };
}

describe('pythonPackages', () => {
  let mod: typeof import('./pythonPackages');

  const realProcess = { platform: process.platform, arch: process.arch };

  async function loadOn(platform: string, arch: string): Promise<void> {
    Object.defineProperty(process, 'platform', { value: platform });
    Object.defineProperty(process, 'arch', { value: arch });
    vi.resetModules();
    mod = await import('./pythonPackages');
  }

  beforeEach(async () => {
    mockSpawn.mockReset();
    await loadOn('linux', 'x64');
  });

  afterEach(() => {
    Object.defineProperty(process, 'platform', { value: realProcess.platform });
    Object.defineProperty(process, 'arch', { value: realProcess.arch });
  });

  it('builds one group per selected module, core first', () => {
    expect(mod.buildPipGroups(ALL_MODULES, LANGUAGES, CONFIG)).toEqual([
      { module: 'core', requirements: ['core-one'] },
      { module: 'language', requirements: ['aa-core'] },
      { module: 'ocr', requirements: ['aa-ocr'] },
      { module: 'llm', requirements: ['llm-one'] },
      { module: 'voice', requirements: ['voice-one', 'aa-voice'] },
    ]);
  });

  it.each([
    ['win32', 'x64', []],
    ['linux', 'x64', []],
    ['darwin', 'arm64', ['mlx==0.31.1', 'mlx-metal==0.31.1', 'mlx-lm==0.31.2', 'mlx-audio==0.4.4']],
  ])('asks for mlx packages only where they exist: %s %s', async (platform, arch, expected) => {
    await loadOn(platform, arch);

    const voice = mod.buildPipGroups(ALL_MODULES, {}, SHIPPED_REQUIREMENTS).find((group) => group.module === 'voice');

    expect(voice?.requirements.filter((requirement) => requirement.startsWith('mlx'))).toEqual(expected);
    expect(voice?.requirements).toContain('kokoro==0.9.4');
  });

  it('leaves out the modules that need torch on Intel Macs, which torch no longer supports', async () => {
    await loadOn('darwin', 'x64');

    const groups = mod.buildPipGroups(ALL_MODULES, LANGUAGES, SHIPPED_REQUIREMENTS);

    expect(groups.map((group) => group.module)).toEqual(['core', 'language', 'ocr']);
    expect(groups.flatMap((group) => group.requirements).filter((requirement) => requirement.startsWith('torch'))).toEqual([]);
  });

  it('keeps the reader installable on Intel Macs with what still exists for them', async () => {
    const languages: LanguageDataMap = {
      aa: { name: 'Alpha', runtime: { python: { packagesByComponent: { ocr: ['paddlepaddle==3.2.2', 'paddleocr>=2.7.3', 'manga-ocr'] } } } },
    };
    const readerPackages = () => mod.buildPipGroups(ALL_MODULES, languages, CONFIG).find((group) => group.module === 'ocr')?.requirements;

    expect(readerPackages()).toEqual(['manga-ocr', 'paddleocr>=2.7.3', 'paddlepaddle==3.2.2']);
    await loadOn('darwin', 'x64');
    expect(readerPackages()).toEqual(['paddleocr>=2.7.3', 'paddlepaddle==3.0.0']);
  });

  it('installs the ready-made build of a package that otherwise needs a compiler', () => {
    const japanese: LanguageDataMap = {
      ja: { name: 'Japanese', runtime: { python: { packagesByComponent: { voice: ['misaki', 'pyopenjtalk'] } } } },
    };

    const voice = mod.buildPipGroups(ALL_MODULES, japanese, CONFIG).find((group) => group.module === 'voice');

    expect(voice?.requirements).toEqual(['voice-one', 'misaki', 'pyopenjtalk-plus']);
  });

  it('installs the remaining modules when one fails, and gives the reason pip printed', async () => {
    mockSpawn.mockImplementation((_command: string, args: string[]) => (
      args.includes('aa-ocr')
        ? makePip(1, 'WARNING: retrying\nERROR: No matching distribution found for aa-ocr\n')
        : makePip(0)
    ));

    const failures = await mod.installPipGroups(COMMAND, mod.buildPipGroups(ALL_MODULES, LANGUAGES, CONFIG));

    expect(failures).toEqual([{ module: 'ocr', reason: 'No matching distribution found for aa-ocr' }]);
    expect(mockSpawn.mock.calls.at(-1)?.[1]).toEqual(['install', 'core-one', 'aa-core', 'llm-one', 'voice-one', 'aa-voice']);
    expect(mod.describePipFailures(failures)).toBe('OCR reader support could not be installed: No matching distribution found for aa-ocr');
  });

  it.each([[true, ['install', 'spacy']], [false, ['install', 'spacy', WEB_PACKAGE]]])(
    'loads a package from its web address only when it is missing (installed: %s)',
    async (installed, expectedArgs) => {
      const runtime = createTempDir('mlearn-python-packages-');
      const distInfo = path.join(runtime.tmpDir, 'lib', 'python3.11', 'site-packages', 'es_core_news_sm-3.8.0.dist-info');
      fs.mkdirSync(distInfo, { recursive: true });
      if (installed) fs.writeFileSync(path.join(distInfo, 'RECORD'), '');
      mockSpawn.mockImplementation(() => makePip(0));

      await mod.installPipGroups({ ...COMMAND, cwd: runtime.tmpDir }, [{ module: 'language', requirements: ['spacy', WEB_PACKAGE] }]);

      expect(mockSpawn.mock.calls[0][1]).toEqual(expectedArgs);
      runtime.cleanup();
    },
  );

  it.each([
    ['26.0.1', ['install', '--uploaded-prior-to', '2026-08-14T00:00:00Z', 'core-one']],
    ['25.3', ['install', 'core-one']],
  ])('freezes the package versions by date when pip %s allows it', async (pipVersion, expectedArgs) => {
    const runtime = createTempDir('mlearn-python-packages-');
    fs.mkdirSync(path.join(runtime.tmpDir, 'lib', 'python3.11', 'site-packages', `pip-${pipVersion}.dist-info`), { recursive: true });
    mockSpawn.mockImplementation(() => makePip(0));

    await mod.installPipGroups({ ...COMMAND, cwd: runtime.tmpDir }, [{ module: 'core', requirements: ['core-one'] }]);

    expect(mockSpawn.mock.calls[0][1]).toEqual(expectedArgs);
    runtime.cleanup();
  });

  it('stops when the core packages fail, also when pip was killed', async () => {
    mockSpawn.mockImplementation(() => makePip(null));

    const failures = await mod.installPipGroups(COMMAND, mod.buildPipGroups(ALL_MODULES, LANGUAGES, CONFIG));

    expect(failures.map((failure) => failure.module)).toEqual(['core']);
    expect(mockSpawn).toHaveBeenCalledOnce();
  });
});

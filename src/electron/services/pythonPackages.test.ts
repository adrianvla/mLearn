import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { LanguageDataMap } from '../../shared/types';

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

  beforeEach(async () => {
    mockSpawn.mockReset();
    vi.resetModules();
    mod = await import('./pythonPackages');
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

  it('stops when the core packages fail, also when pip was killed', async () => {
    mockSpawn.mockImplementation(() => makePip(null));

    const failures = await mod.installPipGroups(COMMAND, mod.buildPipGroups(ALL_MODULES, LANGUAGES, CONFIG));

    expect(failures.map((failure) => failure.module)).toEqual(['core']);
    expect(mockSpawn).toHaveBeenCalledOnce();
  });
});

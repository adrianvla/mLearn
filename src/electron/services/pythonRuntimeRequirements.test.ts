import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import fs from 'fs';
import path from 'path';
import { createTempDir, type TempDir } from '../../../test/helpers/tempDir';

// Voice is left out on Intel Macs; these tests are about the computers that have it.
vi.hoisted(() => {
  if (process.platform === 'darwin') Object.defineProperty(process, 'arch', { value: 'arm64' });
});

const mockSpawn = vi.fn();
let tempDir: TempDir;

vi.mock('child_process', () => ({
  spawn: mockSpawn,
}));

vi.mock('../utils/platform', () => ({
  getResourcePath: vi.fn(() => path.join(tempDir?.tmpDir ?? '/tmp/test-userdata', 'dist-electron')),
  getUserDataPath: vi.fn(() => tempDir?.tmpDir ?? '/tmp/test-userdata'),
  getPythonExecutablePath: vi.fn(() => path.join(tempDir?.tmpDir ?? '/tmp/test-userdata', 'env', 'bin', 'python3')),
  getPipExecutablePath: vi.fn(() => path.join(tempDir?.tmpDir ?? '/tmp/test-userdata', 'env', 'bin', 'pip3')),
  isPackaged: false,
  isWindows: false,
}));

vi.mock('./pythonRuntimePaths', async (importOriginal) => ({
  ...await importOriginal<typeof import('./pythonRuntimePaths')>(),
  readResourceFile: () => JSON.stringify({ core: ['app-core'], ocr: [], llm: ['app-llm'] }),
}));

function makeProcess(exitCode: number) {
  return {
    stdout: { on: vi.fn() },
    stderr: { on: vi.fn() },
    on: vi.fn((event: string, handler: (...args: unknown[]) => void) => {
      if (event === 'close') {
        queueMicrotask(() => handler(exitCode));
      }
      return undefined;
    }),
  };
}

describe('pythonRuntimeRequirements', () => {
  beforeEach(() => {
    tempDir = createTempDir('mlearn-python-runtime-requirements-');
    mockSpawn.mockReset();
    vi.resetModules();
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllEnvs();
    tempDir.cleanup();
  });

  it('installs selected language Python requirements into an existing runtime', async () => {
    const envBin = path.join(tempDir.tmpDir, 'env', 'bin');
    fs.mkdirSync(envBin, { recursive: true });
    fs.writeFileSync(path.join(envBin, 'pip3'), '');
    mockSpawn.mockReturnValue(makeProcess(0));

    const mod = await import('./pythonRuntimeRequirements');
    await mod.ensureLanguagePythonRequirementsInstalled('aa', {
      aa: {
        name: 'Alpha',
        runtime: {
          python: {
            packagesByComponent: {
              core: ['aa-core'],
              ocr: ['aa-ocr'],
              llm: ['aa-llm'],
              voice: ['aa-voice'],
            },
          },
        },
      },
      bb: {
        name: 'Beta',
        runtime: {
          python: {
            packagesByComponent: {
              core: ['bb-core'],
            },
          },
        },
      },
    }, {
      includeLLM: false,
      includeOCR: true,
      includeVoice: true,
    });

    expect(mockSpawn.mock.calls.map((call) => call[1])).toEqual([
      ['install', 'app-core'],
      ['install', 'app-core', 'aa-core'],
      ['install', 'app-core', 'aa-core', 'aa-ocr'],
      ['install', 'app-core', 'aa-core', 'aa-ocr', 'aa-voice'],
    ]);
    expect(mockSpawn).toHaveBeenCalledWith(
      path.join(envBin, 'pip3'),
      ['install', 'app-core'],
      { cwd: path.join(tempDir.tmpDir, 'env') },
    );
  });

  it('verifies selected language Python import checks after installation', async () => {
    const envBin = path.join(tempDir.tmpDir, 'env', 'bin');
    fs.mkdirSync(envBin, { recursive: true });
    fs.writeFileSync(path.join(envBin, 'pip3'), '');
    fs.writeFileSync(path.join(envBin, 'python3'), '');
    mockSpawn.mockReturnValue(makeProcess(0));

    const mod = await import('./pythonRuntimeRequirements');
    await mod.ensureLanguagePythonRequirementsInstalled('aa', {
      aa: {
        name: 'Alpha',
        runtime: {
          python: {
            packagesByComponent: {
              ocr: ['aa-ocr'],
            },
            importChecksByComponent: {
              core: ['aa_core'],
              ocr: ['aa_ocr'],
              voice: ['aa_voice'],
            },
          },
        },
      },
    }, {
      includeLLM: false,
      includeOCR: true,
      includeVoice: false,
    });

    expect(mockSpawn).toHaveBeenCalledWith(
      path.join(envBin, 'pip3'),
      ['install', 'app-core', 'aa-ocr'],
      { cwd: path.join(tempDir.tmpDir, 'env') },
    );
    for (const moduleName of ['aa_core', 'aa_ocr']) {
      expect(mockSpawn).toHaveBeenCalledWith(
        path.join(envBin, 'python3'),
        expect.arrayContaining(['-c', expect.any(String), JSON.stringify([moduleName])]),
        { cwd: path.join(tempDir.tmpDir, 'env') },
      );
    }
  });

  it('rejects when selected language Python import checks fail', async () => {
    const envBin = path.join(tempDir.tmpDir, 'env', 'bin');
    fs.mkdirSync(envBin, { recursive: true });
    fs.writeFileSync(path.join(envBin, 'pip3'), '');
    fs.writeFileSync(path.join(envBin, 'python3'), '');
    mockSpawn.mockImplementation((_command: string, args: string[]) => makeProcess(args[0] === 'install' ? 0 : 1));

    const mod = await import('./pythonRuntimeRequirements');
    await expect(mod.ensureLanguagePythonRequirementsInstalled('aa', {
      aa: {
        name: 'Alpha',
        runtime: {
          python: {
            packagesByComponent: {
              core: ['aa-core'],
            },
            importChecksByComponent: {
              core: ['aa_core'],
            },
          },
        },
      },
    }, {
      includeLLM: false,
      includeOCR: true,
      includeVoice: false,
    })).rejects.toThrow('Python requirement import checks failed');
  });

  it('keeps the language usable and names the module when only an optional module fails', async () => {
    const envBin = path.join(tempDir.tmpDir, 'env', 'bin');
    fs.mkdirSync(envBin, { recursive: true });
    fs.writeFileSync(path.join(envBin, 'pip3'), '');
    mockSpawn.mockImplementation((_command: string, args: string[]) => makeProcess(args.includes('aa-voice') ? 1 : 0));
    const onStatus = vi.fn();

    const mod = await import('./pythonRuntimeRequirements');
    await mod.ensureLanguagePythonRequirementsInstalled('aa', {
      aa: {
        name: 'Alpha',
        runtime: { python: { packagesByComponent: { core: ['aa-core'], voice: ['aa-voice'] } } },
      },
    }, { includeLLM: false, includeOCR: false, includeVoice: true }, { onStatus });

    expect(onStatus).toHaveBeenCalledWith('ERROR: Voice & TTS support could not be installed: pip exited with code 1');
  });

  it('rejects package installation when required language packages need a missing Python runtime', async () => {
    vi.spyOn(process, 'cwd').mockReturnValue(path.join(tempDir.tmpDir, 'repo-without-runtime'));
    const mod = await import('./pythonRuntimeRequirements');

    await expect(mod.ensureLanguagePythonRequirementsInstalled('aa', {
      aa: {
        name: 'Alpha',
        runtime: {
          python: {
            packagesByComponent: {
              core: ['aa-core'],
            },
          },
        },
      },
    }, {
      includeLLM: false,
      includeOCR: false,
      includeVoice: false,
    })).rejects.toThrow('Cannot install Python requirements for aa; the local Python runtime is not installed.');

    expect(mockSpawn).not.toHaveBeenCalled();
  });

  it('allows metadata-only language installs when no Python requirements are declared', async () => {
    const mod = await import('./pythonRuntimeRequirements');

    await expect(mod.ensureLanguagePythonRequirementsInstalled('aa', {
      aa: {
        name: 'Alpha',
      },
    }, {
      includeLLM: false,
      includeOCR: false,
      includeVoice: false,
    })).resolves.toBeUndefined();

    expect(mockSpawn).not.toHaveBeenCalled();
  });

  it('finds the development runtime from the compiled Electron resource path without NODE_ENV', async () => {
    vi.spyOn(process, 'cwd').mockReturnValue(path.join(tempDir.tmpDir, 'repo-without-runtime'));
    const envBin = path.join(tempDir.tmpDir, 'dist-electron', 'env', 'bin');
    fs.mkdirSync(envBin, { recursive: true });
    fs.writeFileSync(path.join(envBin, 'pip3'), '');
    mockSpawn.mockReturnValue(makeProcess(0));
    vi.stubEnv('NODE_ENV', '');

    const mod = await import('./pythonRuntimeRequirements');
    await mod.ensureLanguagePythonRequirementsInstalled('aa', {
      aa: {
        name: 'Alpha',
        runtime: {
          python: {
            packagesByComponent: {
              core: ['aa-core'],
            },
          },
        },
      },
    }, {
      includeLLM: false,
      includeOCR: false,
      includeVoice: false,
    });

    expect(mockSpawn).toHaveBeenCalledWith(
      path.join(envBin, 'pip3'),
      ['install', 'app-core', 'aa-core'],
      { cwd: path.join(tempDir.tmpDir, 'dist-electron', 'env') },
    );
  });

  it('rejects when pip exits unsuccessfully for an existing runtime', async () => {
    const envBin = path.join(tempDir.tmpDir, 'env', 'bin');
    fs.mkdirSync(envBin, { recursive: true });
    fs.writeFileSync(path.join(envBin, 'pip3'), '');
    mockSpawn.mockReturnValue(makeProcess(1));

    const mod = await import('./pythonRuntimeRequirements');

    await expect(mod.ensureLanguagePythonRequirementsInstalled('aa', {
      aa: {
        name: 'Alpha',
        runtime: {
          python: {
            packagesByComponent: {
              core: ['aa-core'],
            },
          },
        },
      },
    }, {
      includeLLM: false,
      includeOCR: false,
      includeVoice: false,
    })).rejects.toThrow('pip exited with code 1');
  });
});

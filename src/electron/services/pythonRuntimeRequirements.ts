import { spawn } from 'child_process';
import path from 'path';
import type { InstallOptions, LanguageDataMap } from '../../shared/types';
import {
  getLanguagePythonImportChecksForInstall,
  getLanguagePythonRequirementsForInstall,
} from '../../shared/languageFeatures';
import { getLogger } from '../../shared/utils/logger';
import { getPipCommandCandidates, type PipCommand } from './pythonRuntimePaths';
import { buildPipGroups, describePipFailures, installPipGroups, loadPipRequirementsConfig } from './pythonPackages';
import { isWindows } from '../utils/platform';

const log = getLogger('electron.pythonRuntimeRequirements');

interface LanguagePythonRequirementInstallCallbacks {
  onStatus?: (message: string) => void;
}

function emitStatus(callbacks: LanguagePythonRequirementInstallCallbacks | undefined, message: string): void {
  callbacks?.onStatus?.(message);
}

function getPythonCommandForRuntime(command: PipCommand): { command: string; argsPrefix: string[] } {
  const basename = path.basename(command.command).toLowerCase();
  if (isWindows || basename.startsWith('python')) {
    return { command: command.command, argsPrefix: [] };
  }

  return {
    command: path.join(command.cwd, 'bin', 'python3'),
    argsPrefix: [],
  };
}

function verifyImportChecks(
  command: PipCommand,
  imports: string[],
  callbacks?: LanguagePythonRequirementInstallCallbacks,
): Promise<void> {
  if (imports.length === 0) return Promise.resolve();
  emitStatus(callbacks, `Verifying language Python imports: ${imports.join(', ')}`);
  const pythonCommand = getPythonCommandForRuntime(command);
  const script = `
import importlib
import json
import sys

# On Windows, torch cannot be loaded any more once another package has loaded paddle.
try:
    import torch
except Exception:
    pass

failed = []
for module_name in json.loads(sys.argv[1]):
    try:
        importlib.import_module(module_name)
    except Exception as exc:
        failed.append(f"{module_name}: {exc}")

if failed:
    for failure in failed:
        print(f"FAIL:{failure}")
    raise SystemExit(1)
`.trim();

  return new Promise((resolve, reject) => {
    const verifyProcess = spawn(
      pythonCommand.command,
      [...pythonCommand.argsPrefix, '-c', script, JSON.stringify(imports)],
      { cwd: command.cwd },
    );
    let output = '';
    verifyProcess.stdout?.on('data', (data) => { output += data.toString(); });
    verifyProcess.stderr?.on('data', (data) => { output += data.toString(); });
    verifyProcess.on('error', reject);
    verifyProcess.on('close', (code) => {
      if (code === 0 || code === null) {
        resolve();
        return;
      }
      const failed = output.match(/^FAIL:.*$/gm)?.map((line) => line.trim()).join('\n');
      reject(new Error(`Python requirement import checks failed: ${failed || output.trim() || `exit ${code}`}`));
    });
  });
}

export async function ensureLanguagePythonRequirementsInstalled(
  language: string,
  langData: LanguageDataMap,
  options: InstallOptions,
  callbacks?: LanguagePythonRequirementInstallCallbacks,
): Promise<void> {
  const data = langData[language];
  if (!data) return;

  const languageOnly = { [language]: data };
  const requirements = getLanguagePythonRequirementsForInstall(languageOnly, options);
  const importChecks = getLanguagePythonImportChecksForInstall(languageOnly, options);
  if (requirements.length === 0 && importChecks.length === 0) return;

  const [pipCommand] = getPipCommandCandidates();
  if (!pipCommand) {
    throw new Error(`Cannot install Python requirements for ${language}; the local Python runtime is not installed.`);
  }

  const noModules: InstallOptions = { includeLLM: false, includeOCR: false, includeVoice: false };
  const coreImportChecks = getLanguagePythonImportChecksForInstall(languageOnly, noModules);
  const reportMissingModule = (message: string): void => {
    log.error(message);
    emitStatus(callbacks, `ERROR: ${message}`);
  };

  if (requirements.length > 0) {
    emitStatus(callbacks, `Installing language Python packages: ${requirements.join(', ')}`);
    const { core } = loadPipRequirementsConfig();
    const groups = buildPipGroups(options, languageOnly, { core, ocr: [], llm: [] });
    const failures = await installPipGroups(pipCommand, groups, {
      onOutput: (text) => { if (text.trim()) emitStatus(callbacks, text.trim()); },
    });
    const required = failures.filter(({ module }) => module === 'core' || module === 'language');
    if (required.length > 0) throw new Error(describePipFailures(required));
    if (failures.length > 0) reportMissingModule(describePipFailures(failures));
  }

  await verifyImportChecks(pipCommand, coreImportChecks, callbacks);
  try {
    await verifyImportChecks(pipCommand, importChecks.filter((check) => !coreImportChecks.includes(check)), callbacks);
  } catch (error) {
    reportMissingModule(error instanceof Error ? error.message : String(error));
  }
}

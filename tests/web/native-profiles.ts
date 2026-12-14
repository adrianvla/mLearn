/// <reference types="node" />
import { preparedProfile, type startRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';

/** English installed with its Knowledge catalog prepared, built once per test process and copied per test. */
export function englishCatalog() {
  return preparedProfile('english-catalog', async (native: Awaited<ReturnType<typeof startRuntimeBrowserQa>>) => {
    const client = createRuntimeBrowserClient(native);
    const packageId = 'org.mlearn.english';
    await client.availablePackages();
    await client.installPackage(client.prepareInstall(packageId));
    const prepared = await client.prepareCollectionCatalog(client.prepareCollection(packageId));
    if (prepared.phase !== 'succeeded') throw new Error(`English catalog preparation ended ${prepared.phase}`);
  });
}

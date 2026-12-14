import { useEffect } from 'react';
import { usePathname, useGlobalSearchParams, useRouter } from 'expo-router';
import { useRuntime } from './RuntimeProvider';

/** Native asks only to open the entry; clipboard access still requires its own action. */
export function ExternalDefinitionEntry() {
  const host = useRuntime();
  const router = useRouter();
  const path = usePathname();
  const { id, materialId, proposalId, reviewSessionId, reviewEncounterId, external } = useGlobalSearchParams();
  const isLookup = path === '/reader' && external === '1'
    && !id && !materialId && !proposalId && !reviewSessionId && !reviewEncounterId;
  useEffect(() => {
    if (!host.available || !host.externalCapture?.screen) return;
    let active = true;
    let unsubscribe: (() => void) | undefined;
    host.externalCapture.subscribeLookup(() => {
      if (active && !isLookup) router.push({ pathname: '/reader', params: { external: '1' } });
    }).then(stop => { if (active) unsubscribe = stop; else stop(); }, () => {
      // The visible Reader actions remain available when the shortcut cannot connect.
    });
    return () => { active = false; unsubscribe?.(); };
  }, [host, isLookup, router]);
  return null;
}

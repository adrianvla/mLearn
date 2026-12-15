import { createContext, useContext, useMemo, useEffect, useLayoutEffect, useState, type PropsWithChildren } from 'react';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { createHost } from '../host/createHost';
import {applyTheme} from '@mlearn/theme/runtime';
import type { Host } from '../host/types';
export type { Playback, SpeechHost } from '../host/speechCapture';
export type { ExternalCaptureKind } from '../host/externalCapture';
export type { ExchangeHost } from '../host/types';
import { WindowChrome, subscribeWindowControls, windowControlsWidth } from '../host/WindowChrome';
import { UIProvider } from '@mlearn/ui/provider';
import type { ViewPreferences } from '@mlearn/contracts';
import { ViewPreferencesContext } from './ViewPreferences';

const RuntimeContext = createContext<Host | null>(null);
const WindowControlsContext = createContext(0);
export function RuntimeProvider({ children }: PropsWithChildren) {
  const host = useMemo(createHost, []);
  const [windowMaterial, setWindowMaterial] = useState(false);
  const [windowControls, setWindowControls] = useState(windowControlsWidth);
  useEffect(() => {
    let active = true;
    let stop: (() => void) | undefined;
    subscribeWindowControls(width => { if (active) setWindowControls(width); })
      .then(unsubscribe => { if (active) stop = unsubscribe; else unsubscribe(); })
      // Without resize events the inset read at startup stands: it is 0 wherever no lights are drawn.
      .catch(() => { /* kept: the startup inset is already the right default */ });
    return () => { active = false; stop?.(); };
  }, []);
  const [viewPreferences, setViewPreferences] = useState<ViewPreferences | null>(null);
  const [connected, setConnected] = useState(false);
  useLayoutEffect(() => {
    if (host.available && host.initialTheme) applyTheme(host.initialTheme);
  }, [host]);
  useEffect(() => {
    if (!host.available || !host.subscribeWindowMaterial) return;
    let active = true;
    let stop: (() => void) | undefined;
    host.subscribeWindowMaterial(value => { if (active) setWindowMaterial(value); })
      .then(unsubscribe => { if (active) stop = unsubscribe; else unsubscribe(); })
      // Without native translucency the opaque theme background is the supported presentation;
      // the host records the platform reason in its own log.
      .catch(() => { if (active) setWindowMaterial(false); });
    return () => { active = false; stop?.(); };
  }, [host]);
  useEffect(()=>{let active=true;if(host.available)host.client.snapshot().then(s=>{if(active){applyTheme(s.theme);setViewPreferences(s.viewPreferences??null);setConnected(true);}}).catch(()=>{/* Screens expose runtime recovery beside their action. */});return()=>{active=false;};},[host]);
  // Effects run after their commit, so this fires once the first screen has rendered with a
  // runtime client that has answered; the host prints its readiness line once.
  useEffect(() => {
    if (!connected || !host.available || !host.reportReady) return;
    host.reportReady().catch((error: unknown) => console.error('Development readiness was not reported', error));
  }, [connected, host]);
  const view = useMemo(() => ({ value: viewPreferences, publish: setViewPreferences }), [viewPreferences]);
  return <RuntimeContext.Provider value={host}><WindowControlsContext.Provider value={windowControls}>
    <ViewPreferencesContext.Provider value={view}><UIProvider windowMaterial={windowMaterial}>
    {children}<WindowChrome />
  </UIProvider></ViewPreferencesContext.Provider></WindowControlsContext.Provider></RuntimeContext.Provider>;
}
/** Leading inset for chrome that sits beside the window's traffic lights; 0 while none are shown. */
export function useWindowControlsWidth(): number {
  const width = useContext(WindowControlsContext);
  // Window controls belong to a desktop window; a touch screen has none to leave room for.
  return useFormFactor() === 'desktop' ? width : 0;
}
export function useRuntime(): Host {
  const host = useContext(RuntimeContext);
  if (!host) throw new Error('RuntimeProvider is missing');
  return host;
}

import { createContext, useContext, useMemo, useEffect, useLayoutEffect, useState, type PropsWithChildren } from 'react';
import { Appearance } from 'react-native';
import { interfaceLanguage, systemLanguages } from '@mlearn/texts';
import { systemTheme } from '@mlearn/theme';
import { createHost } from '../host/createHost';
import {applyTheme} from '@mlearn/theme/runtime';
import type { Host } from '../host/types';
export type { Playback, SpeechHost } from '../host/speechCapture';
export type { ExternalCaptureKind } from '../host/externalCapture';
export type { ExchangeHost } from '../host/types';
import { WindowChrome, subscribeWindowControls, windowControlsWidth } from '../host/WindowChrome';
import { UIProvider } from '@mlearn/ui/provider';
import { findWritingFontsWith } from '@mlearn/ui/writing';
import type { ViewPreferences } from '@mlearn/contracts';
import { ViewPreferencesContext } from './ViewPreferences';
import { keepFailuresIn } from '../features/failure';

const RuntimeContext = createContext<Host | null>(null);
const WindowControlsContext = createContext(0);
export function RuntimeProvider({ children }: PropsWithChildren) {
  const host = useMemo(() => {
    const created = createHost();
    // Before the first text is drawn.
    if (created.available && created.writingFont) findWritingFontsWith(created.writingFont);
    // Before any screen asks for anything, because what was met decides what is asked.
    if (created.available) created.client.saveKeptMeetings()
      .catch(() => { /* They stay kept and are saved at the next start. */ });
    return created;
  }, []);
  const [windowBackdrop, setWindowBackdrop] = useState(false);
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
  // The desktop window arrives with the saved theme; a later runtime failure never replaces it. Without one
  // (no runtime, or its startup read failed) the system appearance stands in until the runtime answers.
  useLayoutEffect(() => {
    applyTheme((host.available ? host.initialTheme : undefined) ?? systemTheme(Appearance.getColorScheme()));
  }, [host]);
  useEffect(() => { if (host.available) keepFailuresIn(host.client.keepFailure); }, [host]);
  useEffect(() => {
    if (!host.available || !host.subscribeWindowBackdrop) return;
    let active = true;
    let stop: (() => void) | undefined;
    host.subscribeWindowBackdrop(value => { if (active) setWindowBackdrop(value); })
      .then(unsubscribe => { if (active) stop = unsubscribe; else unsubscribe(); })
      // Without native translucency the opaque theme background is the supported presentation;
      // the host records the platform reason in its own log.
      .catch(() => { if (active) setWindowBackdrop(false); });
    return () => { active = false; stop?.(); };
  }, [host]);
  useEffect(()=>{let active=true;if(host.available)host.client.snapshot().then(s=>{if(active){applyTheme(s.theme);setViewPreferences(s.viewPreferences??null);setConnected(true);}}).catch(()=>{/* Screens expose runtime recovery beside their action. */});return()=>{active=false;};},[host]);
  // Effects run after their commit, so this fires once the first screen has rendered with a
  // runtime client that has answered; the host prints its readiness line once.
  useEffect(() => {
    if (!connected || !host.available || !host.reportReady) return;
    host.reportReady().catch((error: unknown) => console.error('Development readiness was not reported', error));
  }, [connected, host]);
  const language = interfaceLanguage(viewPreferences ? viewPreferences.interfaceLanguage : host.available ? host.initialLanguage : null, systemLanguages());
  const view = useMemo(() => ({ value: viewPreferences, publish: setViewPreferences }), [viewPreferences]);
  return <RuntimeContext.Provider value={host}><WindowControlsContext.Provider value={windowControls}>
    <ViewPreferencesContext.Provider value={view}><UIProvider windowBackdrop={windowBackdrop} language={language}>
    {children}<WindowChrome />
  </UIProvider></ViewPreferencesContext.Provider></WindowControlsContext.Provider></RuntimeContext.Provider>;
}
/** Leading inset for chrome that sits beside the window's traffic lights; 0 while none are shown. */
export function useWindowControlsWidth(): number {
  return useContext(WindowControlsContext);
}
export function useRuntime(): Host {
  const host = useContext(RuntimeContext);
  if (!host) throw new Error('RuntimeProvider is missing');
  return host;
}

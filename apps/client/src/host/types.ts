import type { RuntimeClient } from '@mlearn/runtime-client';
import type { AuthoredMediaHost } from './authoredMedia';
import type { ImageOcrHost } from './imageOcr';
import type { OcrModelsHost } from './ocrModels';
import type { SpeechHost } from './speechCapture';
import type { ExternalCaptureHost } from './externalCapture';
import type { MediaPlayerProps } from './MediaPlayer.types';
import type { ComponentType } from 'react';
import type { FindWritingFont } from '@mlearn/ui/writing';
import { type Phrase } from '@mlearn/texts';
export type PickedImageCollection = {
  readonly paths: string[];
  /** Missing where the system names no file. */
  readonly title: string | null;
  readonly release: () => Promise<void>;
};
export type MediaHost = {readonly MediaPlayer:ComponentType<MediaPlayerProps>;subscribeDrop?:(handler:(paths:string[])=>void)=>Promise<()=>void>;pick(subtitles:boolean):Promise<string|null>;releasePicked(path:string):Promise<void>;uri(source:import("@mlearn/contracts").SourceRecord):string};
export type DocumentHost = {
  readonly supportsFolders: boolean;
  pickImages(folder: boolean, signal?: AbortSignal): Promise<PickedImageCollection|null>;
  pick():Promise<string|null>;
  releasePicked(path:string):Promise<void>;
  uri(location:import('@mlearn/contracts').DocumentResourceLocation):Promise<string>;
};
/** Picks exchange sources and destinations. A picked source is a path the runtime only reads. */
export type ExchangeHost = {
  pickSource(): Promise<{ path: string; release: () => Promise<void> } | null>;
  pickDestination(name: string): Promise<string | null>;
};
export type Host = { available: true; exchange?: ExchangeHost; client: RuntimeClient; media:MediaHost; documents:DocumentHost; ocr:ImageOcrHost; authoredMedia:AuthoredMediaHost;
  copyText:(text:string)=>Promise<void>;
  /** Starts the interface again, so that no screen keeps showing a replaced profile. */
  reload: () => Promise<void>;
  ocrModels?: OcrModelsHost;
  speech?: SpeechHost;
  externalCapture?: ExternalCaptureHost;
  initialTheme?: import('@mlearn/contracts').ThemeDocument;
  /** The saved language of the interface; `null` follows the system. */
  initialLanguage?: string | null;
  subscribeWindowBackdrop?:(handler:(active:boolean)=>void)=>Promise<()=>void>;
  /** How this system draws a writing in its own letter shapes. Missing: naming the language is enough. */
  writingFont?: FindWritingFont;
  /** Development builds: tells the host the first screen is usable, for launch tooling. */
  reportReady?:()=>Promise<void>;
} | { available: false; label: Phrase; reason: Phrase };

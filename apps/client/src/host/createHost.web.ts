import {getCurrentWebview} from '@tauri-apps/api/webview';
import { invoke as call, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { ThemeDocument } from '@mlearn/contracts';
import { createRuntimeClient } from '@mlearn/runtime-client';
import type { Host } from './types';
import { MediaPlayer } from './MediaPlayer';
import { captureAuthoredMedia } from './authoredMedia';
import type { MaterialMediaKind } from '@mlearn/contracts';
import { createImageOcrHost } from './imageOcr';
import { RuntimeError } from '@mlearn/runtime-client';
import { interfaceLanguage, text, worded, type Phrase } from '@mlearn/texts';
import { createOcrModelsHost } from './ocrModels';
import { nativeControlFailure } from './nativeControlFailure';
import { createBrowserSpeech } from './speechCapture';
import { parseExternalCapture } from './externalCapture';
import { desktopWritingFont, likelyWriting, type SystemFont } from './writingFont';

declare global {
  interface Window {
    readonly __MLEARN_MEDIA_BASE__?: string;
    readonly __MLEARN_INITIAL_THEME__?: ThemeDocument;
    readonly __MLEARN_INITIAL_LANGUAGE__?: string | null;
    readonly __MLEARN_SCREEN_CAPTURE__?: boolean;
  }
}

/** Every call to the desktop goes through here, so that a refusal keeps its kind. */
function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return call<T>(command, args).catch(nativeControlFailure);
}

const pictures: Phrase = text('file.images');
const ownFiles: Readonly<Record<MaterialMediaKind, Phrase>> = { image: pictures, audio: text('file.sounds'), video: text('source.videos') };
/** What a file picker of the system lists, in the language the page is in. Windows and Linux show it. */
const listed = (files: Phrase): string => worded(interfaceLanguage(document.documentElement.lang, []), files).text;

export function createHost(): Host {
  if (!isTauri()) return { available: false, label: text('host.browser'), reason: text('host.browserHelp') };
  const mediaBase = window.__MLEARN_MEDIA_BASE__;
  if (!mediaBase) throw new Error('Desktop media transport was not initialized');
  return {
    available: true,
    copyText:text=>invoke<void>('copy_text',{text}),
    reload: async () => window.location.reload(),
    externalCapture: {
      screen: window.__MLEARN_SCREEN_CAPTURE__ === true,
      capture: (kind, packageId, name) => invoke<unknown>('capture_external', { request: { kind, packageId, name } })
        .then(parseExternalCapture, parseExternalCapture),
      subscribeLookup: open => listen('external-definition-requested', () => open()),
    },
    ...(__DEV__ ? { reportReady:()=>invoke<void>('report_dev_ready') } : {}),
    initialTheme: window.__MLEARN_INITIAL_THEME__,
    initialLanguage: window.__MLEARN_INITIAL_LANGUAGE__,
    writingFont: tag => invoke<SystemFont>('writing_font', { writing: likelyWriting(tag) }).then(desktopWritingFont),
    documents:{
      supportsFolders:true,
      async pickImages(folder,signal){
        const value=await invoke<unknown>('pick_images',{folder,name:listed(pictures)});
        if(signal?.aborted)throw new RuntimeError('cancelled','Image selection cancelled.');
        if(value===null)return null;
        if(!value||typeof value!=='object'||!('paths'in value)||!Array.isArray(value.paths)||value.paths.length>128
          ||!value.paths.every((path:unknown)=>typeof path==='string'&&path.length>0&&path.length<=4096)
          ||!('title'in value)||typeof value.title!=='string')
          throw new RuntimeError('bug','Malformed selected image collection.');
        return {paths:value.paths,title:value.title,release:()=>Promise.resolve()};
      },
      pick:()=>invoke<string|null>('pick_document',{name:listed(text('source.documents'))}),
      releasePicked:path=>invoke<void>('release_media_capture',{path}),
      uri:location=>invoke<string>('document_image_uri',{sourceId:location.sourceId,resourceId:location.resourceId}),
    },
    ocr:createImageOcrHost({
      providers:()=>invoke<unknown>('ocr_providers'),
      reserve:jobId=>invoke<void>('reserve_ocr',{jobId}),
      recognize:(jobId,request)=>invoke<unknown>('recognize_image',{jobId,request}),
      cancel:jobId=>invoke<void>('cancel_ocr',{jobId}),
      uri:(sourceId,resourceId,crop)=>invoke<string>('image_page_uri',{sourceId,resourceId,crop:crop ?? null}),
    }),
    ocrModels: createOcrModelsHost((command, args) => invoke<unknown>(command, args)),
    exchange: {
      async pickSource() {
        const path = await invoke<string | null>('pick_exchange_source', { name: listed(text('file.exports')) });
        return path ? { path, release: async () => {} } : null;
      },
      pickDestination: name => invoke<string | null>('pick_exchange_destination', { name }),
    },
    speech: createBrowserSpeech(),
    authoredMedia:{
      capture:captureAuthoredMedia({
        reserve:jobId=>invoke<void>('reserve_media_capture',{jobId}),
        capture:(jobId,request)=>invoke<unknown>('capture_media',{jobId,request}),
        cancel:jobId=>invoke<void>('cancel_media_capture',{jobId}),
        release:path=>invoke<void>('release_media_capture',{path}),
        commandId:()=>crypto.randomUUID(),
      }),
      async pick(kind){
        const picked=await invoke<{path:string;name:string;kind:MaterialMediaKind}|null>('pick_authored_media',{kind,name:listed(ownFiles[kind])});
        return picked?{...picked,release:()=>invoke<void>('release_media_capture',{path:picked.path})}:null;
      },
      uri:id=>invoke<string>('authored_media_uri',{id}),
      export:id=>invoke<boolean>('export_authored_media',{id}),
    },
    subscribeWindowBackdrop: async handler => {
      let receivedEvent = false;
      const stop = await listen<boolean>('window-material-changed', event => {
        receivedEvent = true;
        handler(event.payload);
      });
      try {
        const active = await invoke<boolean>('window_material_active');
        // A newer native transition can arrive while the initial read is in flight.
        if (!receivedEvent) handler(active);
      } catch (error) {
        stop();
        throw error;
      }
      return stop;
    },
    media:{MediaPlayer,subscribeDrop:handler=>getCurrentWebview().onDragDropEvent(event=>{if(event.payload.type==='drop')handler(event.payload.paths);}),releasePicked:async()=>{},pick:(subtitles)=>invoke<string|null>('pick_local_file',{subtitles,name:listed(text(subtitles?'source.subtitles':'source.videos'))}),uri:(source)=>`${mediaBase}${encodeURIComponent(source.id)}`},
    client: createRuntimeClient({ execute: (request) => invoke<string>('runtime_execute', { request }),
      boundedReads: {
        begin:()=>invoke<string>('begin_bounded_read'),
        execute:(id,request)=>invoke<string>('execute_bounded_read',{id,request}),
        cancel:id=>invoke<void>('cancel_bounded_read',{id}),
      },
      reviewValidation: {
        begin:request=>invoke<string>('begin_review_validation',{request}),
        execute:(id,request)=>invoke<string>('execute_review_validation',{id,request}),
        cancel:id=>invoke<void>('cancel_review_validation',{id}),
      },
      cancelSourceOpen:()=>invoke<void>('cancel_source_open'),commandId: () => crypto.randomUUID() }),
  };
}

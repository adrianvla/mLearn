import { isRelatedPage, isWatchResponse } from './watchProtocol';
import { RESPONSE_BYTES, SPEECH_MESSAGE_BYTES } from '@mlearn/contracts';
import type { FileKind, Candidate, DeviceCommand, DeviceStatus, Shown, Tap, MeetingReport, TapKind, MetItem } from '@mlearn/contracts';
import { createMaterialClient } from './materialClient';
import { createMaterialBulkClient } from './materialBulkClient';
import { createMaterialProposalClient } from './materialProposalClient';
import { createReviewClient } from './reviewClient';
import { createPlanClient } from './planClient';
import { createLearnerClient } from './learnerClient';
import { createStorageClient } from './storageClient';
import { createManagedClient } from './managedClient';
import { createDocumentClient } from './documentClient';
import { createOcrClient } from './ocrClient';
import { createConversationClient } from './conversationClient';
import { createSpeechClient } from './speechClient';
import { createWatchTogetherClient } from './watchTogetherClient';
import { createExchangeClient } from './exchangeClient';
import { createCollectionClient } from './collectionClient';
import { isMaterialResponse } from './materialProtocol';
import { isSourceAnchor } from './sourceProtocol';
import { isEvidencePage } from './knowledgeProtocol';
import { failedAs, isFailure, RuntimeError } from './errors';
import { places } from './places';
export { candidatesOf, isWord } from './tokens';
export { failedAs, failureOf, isFailure, RuntimeError, type Why } from './errors';
export type { CaptureResult } from './materialClient';
export { follow } from './follow';
export type { NextChange } from './follow';
export { isPackageInstallStatus } from './watchProtocol';
export { isOcrPage, isOcrProvider, isOcrRect, isOcrResponse } from './ocrProtocol';
import { isEnvironment } from './knowledgeProtocol';
import type { Environment, WordMark, Request, Response, Snapshot, SourceAnchor, StarCollapse, ThemeDocument, Topic, EvidenceQuery, RelatedQuery, InspectionTrigger, PackageInstallCommand, SubtitleDirection, SourceRecord, ViewPreferences } from '@mlearn/contracts';

function isViewPreferences(view: ViewPreferences): boolean {
  return Number.isInteger(view.revision) && view.revision >= 0 && view.revision <= 4294967295
    && ['auto', 'always', 'never'].includes(view.starCollapse) && typeof view.inlineLevelScaleChosen === 'boolean'
    && (view.inlineLevelScale === null || typeof view.inlineLevelScale === 'string'
      && view.inlineLevelScale.length <= 512 && view.inlineLevelScale.includes(':'))
    && (view.learningLanguage === null || typeof view.learningLanguage === 'string' && view.learningLanguage.length > 0)
    && (view.interfaceLanguage === null || typeof view.interfaceLanguage === 'string' && view.interfaceLanguage.length > 0)
    && typeof view.pageRail === 'boolean'
    && Array.isArray(view.marks) && view.marks.every(marks => isEnvironment(marks.environment) && marks.environment !== null
      && typeof marks.level === 'boolean' && typeof marks.reading === 'boolean' && Array.isArray(marks.choices));
}

export interface BoundedReadTransport {
  // A typed busy rejection guarantees that native admission created no lease.
  // Other rejected/malformed registration receipts leave native ownership unknown.
  begin(): Promise<string>;
  execute(id: string, request: string): Promise<string>;
  cancel(id: string): Promise<void>;
}

export interface ReviewValidationTransport {
  begin(request: string): Promise<string>;
  execute(id: string, request: string): Promise<string>;
  cancel(id: string): Promise<void>;
}

export interface Transport {
  execute(request: string): Promise<string>;
  commandId(): string;
  cancelSourceOpen?():Promise<void>;
  readonly boundedReads?: BoundedReadTransport;
  readonly reviewValidation?: ReviewValidationTransport;
}

/** A school or the package catalog may take long to answer, so nothing waits behind them. */
function waitsForNetwork(command: Request): boolean {
  return command.type === 'available_packages'
    || command.type === 'managed' && (command.action.kind === 'connect' || command.action.kind === 'sync');
}

const fileKinds = Object.keys({
  video: true, subtitles: true, document: true, images: true, cards: true, archive: true, backup: true, several: true, unknown: true,
} satisfies Record<FileKind, true>) as FileKind[];

/** As long as the core itself waits before it says that it is busy. */
const PATIENCE_MS = 10_000;

export function createRuntimeClient(transport: Transport, patienceMs = PATIENCE_MS) {
  let tail:Promise<void>=Promise.resolve();const queue=places(8,patienceMs);const scopes=places(2,patienceMs);let uncertainOperations=0;let sourceEpoch=0;let cancelInFlight:Promise<void>|null=null;
  type DisplayRead={readonly command:Request;readonly epoch:number;readonly queuedAt:number;readonly resolve:(value:Response)=>void;readonly reject:(reason:unknown)=>void};
  const analysis:{running:boolean;desired:DisplayRead|null}={running:false,desired:null};
  const windows:{running:boolean;desired:DisplayRead|null}={running:false,desired:null};
  const cancelled=()=>new RuntimeError('cancelled','Source work cancelled.');
  async function cancelSourceOpen(){
    sourceEpoch++;
    for(const lane of [analysis,windows]){lane.desired?.reject(cancelled());lane.desired=null;}
    if(!cancelInFlight)cancelInFlight=(transport.cancelSourceOpen?.()??Promise.resolve()).finally(()=>{cancelInFlight=null;});
    await cancelInFlight;
  }
  async function runDisplay(lane:typeof analysis,read:DisplayRead):Promise<void>{
    lane.running=true;
    try{
      if(cancelInFlight)await cancelInFlight;
      if(read.epoch!==sourceEpoch)throw cancelled();
      if(process.env.EXPO_PUBLIC_MLEARN_METRICS==='1')
        console.info(`runtime-queue operation=${read.command.type} elapsed_ms=${(performance.now()-read.queuedAt).toFixed(3)}`);
      const value=await execute(read.command);
      if(read.epoch!==sourceEpoch)throw cancelled();
      read.resolve(value);
    }catch(error){read.reject(error);}
    finally{
      const desired=lane.desired;lane.desired=null;
      if(desired)void runDisplay(lane,desired);else lane.running=false;
    }
  }
  function displayRead(command:Request):Promise<Response>{
    const lane=command.type==='analyze_source'||command.type==='analyze_transcript'||command.type==='analyze_document'||command.type==='analyze_ocr'
      ||command.type==='conversation'&&(command.command.action==='analyze_visible_messages'||command.command.action==='analyze_message_source')?analysis:windows;
    return new Promise((resolve,reject)=>{
      const read={command,epoch:sourceEpoch,queuedAt:performance.now(),resolve,reject};
      if(lane.running){lane.desired?.reject(cancelled());lane.desired=read;}
      else void runDisplay(lane,read);
    });
  }
  async function scopedRequest(
    command:Request,
    capability:Pick<BoundedReadTransport,'execute'|'cancel'>,
    register:(request:string)=>Promise<string>,
    sourceBound:boolean,
    signal?:AbortSignal,
  ):Promise<Response>{
    const stopped=()=>new RuntimeError('cancelled',sourceBound?'Source work cancelled.':'Response validation cancelled.');
    if(signal?.aborted)throw stopped();
    if(uncertainOperations===2)throw new RuntimeError('bug','Native operation completion is unknown; restart the app before retrying.');
    const rawRequest=JSON.stringify(command);
    const epoch=sourceEpoch;
    const turn=scopes.take(signal);
    if(turn){await turn;if(signal?.aborted||sourceBound&&epoch!==sourceEpoch){scopes.give();throw stopped();}}
    let terminal=true;
    let ticket:string|undefined;
    let cancellation:Promise<void>|undefined;
    let cancelFailure:RuntimeError|undefined;
    const abort=()=>{
      if(ticket===undefined||cancellation)return;
      const id=ticket;
      cancellation=(async()=>{
        try{await capability.cancel(id);terminal=true;}
        catch(error){cancelFailure=new RuntimeError('bug',error instanceof Error?error.message:String(error));}
      })();
    };
    // Registration is itself asynchronous: remember aborts before its ticket arrives.
    signal?.addEventListener('abort',abort,{once:true});
    try{
      if(sourceBound&&cancelInFlight)await cancelInFlight;
      if(signal?.aborted||sourceBound&&epoch!==sourceEpoch)throw stopped();
      let id:unknown;
      terminal=false;
      try{id=await register(rawRequest);}
      catch(error){
        if(failedAs(error,'busy')){terminal=true;throw error;}
        throw new RuntimeError('bug',error instanceof Error?error.message:String(error));
      }
      // Handles are opaque, bounded printable tokens, not request or source identities.
      if(typeof id!=='string'||id.length===0||id.length>256||!/^[\x21-\x7e]+$/.test(id))
        throw new RuntimeError('bug','Malformed bounded read handle.');
      const handle=id;
      ticket=handle;
      if(signal?.aborted){abort();throw stopped();}
      if(sourceBound&&epoch!==sourceEpoch){abort();throw stopped();}
      const value=await execute(command,async raw=>{
        try{const result=await capability.execute(handle,raw);terminal=true;return result;}
        catch(error){
          if(error instanceof RuntimeError)throw error;
          throw new RuntimeError('bug',error instanceof Error?error.message:String(error));
        }
      },rawRequest);
      if(signal?.aborted||sourceBound&&epoch!==sourceEpoch)throw stopped();
      return value;
    }catch(error){
      if(!terminal)abort();
      // A lost registration receipt has no ticket to cancel. An abort alone
      // cannot certify drainage or let the caller retire its uncertain intent.
      if(signal?.aborted&&terminal)throw stopped();
      throw error;
    }finally{
      signal?.removeEventListener('abort',abort);
      // Settlement is not proof of native drainage when both receipts were lost.
      // Keep that slot charged; only a native terminal receipt permits reuse.
      try{await cancellation;if(cancelFailure)throw cancelFailure;}
      finally{if(terminal)scopes.give();else uncertainOperations++;}
    }
  }
  async function boundedRead(command:Request,signal?:AbortSignal):Promise<Response>{
    const capability=transport.boundedReads;
    if(!capability)throw new RuntimeError('bug','This host does not support cancellable bounded reads.');
    return scopedRequest(command,capability,()=>capability.begin(),true,signal);
  }
  let readiness:Promise<Response>|null=null;
  async function request(command:Request,signal?:AbortSignal):Promise<Response>{
    // It answers when the learner's owner is ready, which can take seconds, so nothing waits behind it.
    if(command.type==='learner_ready')return readiness??=execute(command).finally(()=>{readiness=null;});
    if(command.type==='progress'||command.type==='storage_usage')return boundedRead(command,signal);
    if(command.type==='search_document'||command.type==='evidence'||command.type==='related'||command.type==='prepare_source_practice'||command.type==='prepare_word_sync'||command.type==='preview_material_practice')return boundedRead(command,signal);
    if(command.type==='review'&&command.command.kind==='capture_response'){
      const capability=transport.reviewValidation;
      if(!capability)throw new RuntimeError('bug','This host does not support cancellable response validation.');
      return scopedRequest(command,capability,raw=>capability.begin(raw),false,signal);
    }
    if(command.type==='analyze_source'||command.type==='analyze_transcript'||command.type==='analyze_document'||command.type==='analyze_ocr'||command.type==='source_window'||command.type==='document_window'
      ||command.type==='conversation'&&(command.command.action==='analyze_visible_messages'||command.command.action==='analyze_message_source'))return displayRead(command);
    if(signal?.aborted)throw cancelled();
    if(waitsForNetwork(command))return execute(command);
    // A queued lookup must not acquire the replacement source's native epoch.
    // Durable claims/checkpoints remain admitted across source cancellation.
    const epoch=sourceEpoch;const sourceAction=['open_source','resume_source','open_document','resume_document','import_image_collection','image_page','read_ocr','ocr_evidence','postprocess_ocr','set_document_language','attach_embedded_subtitles','document_contents','document_resource','attach_subtitles','set_source_language','look_up','inspect_items','return_material_source','return_material_proposal_source','return_review_source','return_source_anchor'].includes(command.type);
    const queuedAt=performance.now();
    const turn=queue.take(signal);if(turn)await turn;
    const previous=tail;let release=()=>{};tail=new Promise<void>(resolve=>{release=resolve;});
    // A read that nobody waits for any more takes no place in the queue.
    let queued=true;const leave=()=>{if(queued){queued=false;queue.give();}};
    signal?.addEventListener('abort',leave,{once:true});
    await previous;
    signal?.removeEventListener('abort',leave);
    if(!queued){release();throw cancelled();}
    if(process.env.EXPO_PUBLIC_MLEARN_METRICS==='1')
      console.info(`runtime-queue operation=${command.type} elapsed_ms=${(performance.now()-queuedAt).toFixed(3)}`);
    try{if(sourceAction&&cancelInFlight)await cancelInFlight;if(sourceAction&&epoch!==sourceEpoch)throw new RuntimeError('cancelled','Source opening cancelled.');const value=await execute(command);if(sourceAction&&epoch!==sourceEpoch)throw new RuntimeError('cancelled','Source opening cancelled.');return value;}finally{queue.give();release();}
  }
  async function execute(command: Request,send:(request:string)=>Promise<string>=raw=>transport.execute(raw),encoded?:string): Promise<Response> {
    const started = performance.now();
    const raw = await send(encoded??JSON.stringify(command));
    if (process.env.EXPO_PUBLIC_MLEARN_METRICS === '1')
      console.info(`runtime-transport operation=${command.type} elapsed_ms=${(performance.now() - started).toFixed(3)}`);
    const limit = command.type === 'speech' && command.command.action === 'synthesize' ? SPEECH_MESSAGE_BYTES : RESPONSE_BYTES;
    if (raw.length > limit) throw new RuntimeError('bug', 'Native response exceeds the message limit.');
    let value:unknown;
    try{value=JSON.parse(raw);}
    catch(error){
      if(error instanceof SyntaxError)throw new RuntimeError('bug','Malformed native response JSON.');
      throw error;
    }
    if (!value || typeof value !== 'object' || !('type' in value) || typeof value.type !== 'string') throw new RuntimeError('bug', 'Malformed native response.');
    const response = value as Response;
    if (response.type === 'error') {
      if (!isFailure(response.failure)) throw new RuntimeError('bug', 'Malformed failure.');
      throw new RuntimeError(response.failure);
    }
    return response;
  }
  async function watch(command:Request,signal?:AbortSignal) {
    const response=await request(command,signal);
    if(!isWatchResponse(response))throw new RuntimeError('bug','Malformed bounded native response.');
    return response;
  }
  /** Waits a moment for a change of this topic. It only waits, so nothing waits behind it. */
  async function nextChange(topic: Topic, after: number | null): Promise<number> {
    const response = await execute({ type: 'next_change', topic, after });
    if (response.type !== 'change' || response.topic !== topic || !Number.isInteger(response.count) || response.count < 0)
      throw new RuntimeError('bug', 'Malformed answer about a change.');
    return response.count;
  }
  function prepareInstall(packageId:string):PackageInstallCommand {
    return {packageId,commandId:transport.commandId()};
  }
  async function installPackage(command:PackageInstallCommand) {
    const response=await execute({type:'install_package',command});
    if(!isWatchResponse(response)||response.type!=='installed')throw new RuntimeError('bug','Missing package installation receipt.');
    return response.package;
  }
  async function packageInstallControl(type:'package_install_status'|'cancel_package_install',commandId:string) {
    // Control reads must not queue behind the transfer whose body is pending.
    const response=await execute({type,commandId});
    if(!isWatchResponse(response)||response.type!=='package_install_status')throw new RuntimeError('bug','Malformed package install status.');
    if(response.status!==null&&response.status.command.commandId!==commandId)throw new RuntimeError('bug','Mismatched package install identity.');
    return response.status;
  }
  return {
    nextChange,
    ...createCollectionClient(request, () => transport.commandId(), execute),
    ...createConversationClient(request, () => transport.commandId(), execute),
    ...createSpeechClient(request, () => transport.commandId()),
    ...createWatchTogetherClient(request, command => execute(command)),
    async devices(command: DeviceCommand): Promise<DeviceStatus> {
      const reply = await request({ type: 'devices', command });
      const s = reply.type === 'devices' ? reply.status : null;
      if (!s || !Array.isArray(s.peers) || s.peers.length > 128 ||
          !s.peers.every(p => p && typeof p.id === 'string' && /^[a-f0-9]{64}$/.test(p.id) &&
            (p.lastSync === null || (typeof p.lastSync === 'string' && p.lastSync.length === 19)) && typeof p.unconfirmed === 'boolean') ||
          !Array.isArray(s.nearby) || s.nearby.length > 16 || !s.nearby.every(a => typeof a === 'string' && a.length <= 64) ||
          (s.port !== null && (!Number.isInteger(s.port) || s.port < 1024 || s.port > 65535)) ||
          (s.relay !== null && (typeof s.relay !== 'string' || s.relay.length > 256)) ||
          (s.address !== null && (typeof s.address !== 'string' || s.address.length > 64)) ||
          (s.pin !== null && (typeof s.pin !== 'string' || !/^\d{8}$/.test(s.pin))) ||
          !Array.isArray(s.conflicts) || s.conflicts.length > 20 || !s.conflicts.every(c => c
            && ['knowledge', 'material', 'review', 'other'].includes(c.kind)
            && ['superseded', 'diverged', 'unavailable', 'newer'].includes(c.reason)
            && typeof c.at === 'string' && c.at.length === 19) ||
          typeof s.failed !== 'boolean' || typeof s.warnLimit !== 'boolean')
        throw new RuntimeError('bug', 'Malformed device status.');
      return s;
    },
    ...createExchangeClient(request, () => transport.commandId()),
    ...createMaterialClient(request, () => transport.commandId()),
    ...createMaterialBulkClient(execute, () => transport.commandId()),
    ...createMaterialProposalClient(request, () => transport.commandId(), execute),
    ...createReviewClient(request, () => transport.commandId()),
    ...createPlanClient(request, () => transport.commandId()),
    ...createLearnerClient(request),
    ...createStorageClient(request),
    ...createManagedClient(request),
    ...createDocumentClient(request),
    ...createOcrClient(request, () => transport.commandId()),
    async returnSourceAnchor(anchor: SourceAnchor) {
      const original = structuredClone(anchor);
      if (!isSourceAnchor(original)) throw new RuntimeError('declined', 'Choose a valid original source span.');
      const response = await request({ type: 'return_source_anchor', anchor: original });
      if (!isMaterialResponse(response) || response.type !== 'material_source' && response.type !== 'document_material_source'
        && response.type !== 'image_material_source' && response.type !== 'conversation_material_source')
        throw new RuntimeError('bug', 'Malformed source return response.');
      const returned = response.anchor;
      if (returned.sourceId !== original.sourceId || returned.contentRevision !== original.contentRevision
        || returned.packageId !== original.packageId || returned.packageVersion !== original.packageVersion
        || returned.text !== original.text
        || JSON.stringify(Object.entries(returned.locator).sort(([a], [b]) => a.localeCompare(b)))
          !== JSON.stringify(Object.entries(original.locator).sort(([a], [b]) => a.localeCompare(b))))
        throw new RuntimeError('bug', 'Source return changed the requested original span.');
      return response;
    },
    prepareInstall,
    installPackage,
    packageInstallStatus:(commandId:string)=>packageInstallControl('package_install_status',commandId),
    cancelPackageInstall:(commandId:string)=>packageInstallControl('cancel_package_install',commandId),
    async removePackage(packageId:string){
      const response=await execute({type:'remove_package',packageId});
      if(!isWatchResponse(response)||response.type!=='package_removed'||response.packageId!==packageId)
        throw new RuntimeError('bug','Missing package removal receipt.');
    },
    async currentPackageInstall(){
      const response=await execute({type:'current_package_install'});
      if(!isWatchResponse(response)||response.type!=='package_install_status')throw new RuntimeError('bug','Malformed current package install status.');
      return response.status;
    },
    cancelSourceOpen,
    beginSourceSession(){
      const ready=cancelSourceOpen();const epoch=sourceEpoch;
      return {ready,isCurrent:()=>epoch===sourceEpoch,cancel:()=>epoch===sourceEpoch?cancelSourceOpen():Promise.resolve()};
    },
    async recentSources(signal?:AbortSignal){ const r=await watch({type:'recent_sources'},signal); if(r.type!=='sources')throw new RuntimeError('bug','Missing sources'); return r.sources; },
    async availablePackages(signal?:AbortSignal){const r=await watch({type:'available_packages'},signal);if(r.type!=='packages')throw new RuntimeError('bug','Missing catalog');return r.packages;},
    /** What the learner chose or dropped. Every way in asks this and nothing else decides it. */
    async whatIs(paths:readonly string[]):Promise<FileKind>{const r=await request({type:'what_is',paths:[...paths]});if(r===null||typeof r!=='object'||!('type' in r)||r.type!=='file_kind'||!('kind' in r)||!fileKinds.includes(r.kind as FileKind))throw new RuntimeError('bug','Malformed file kind.');return r.kind as FileKind;},
    async openSource(path:string,packageId:string){const r=await watch({type:'open_source',path,packageId});if(r.type!=='source')throw new RuntimeError('bug','Missing source');return r.window;},
    async resumeSource(sourceId:string){const r=await watch({type:'resume_source',sourceId});if(r.type!=='source')throw new RuntimeError('bug','Missing source');return r.window;},
    async attachSubtitles(sourceId:string,path:string){const r=await watch({type:'attach_subtitles',sourceId,path});if(r.type!=='source')throw new RuntimeError('bug','Missing source');return r.window;},
    async sourceWindow(sourceId:string,positionMs:number){const r=await watch({type:'source_window',sourceId,positionMs});if(r.type!=='source')throw new RuntimeError('bug','Missing source');return r.window;},
    async transcript(sourceId:string,afterIndex:number|null,query:string){const r=await watch({type:'transcript',sourceId,afterIndex,query});if(r.type!=='transcript')throw new RuntimeError('bug','Missing transcript');return r.page;},
    async cuePosition(sourceId:string,subtitleRevision:string,cueIndex:number){
      const r=await watch({type:'cue_position',sourceId,subtitleRevision,cueIndex});
      if(r.type!=='cue_position'||r.position.sourceId!==sourceId||r.position.subtitleRevision!==subtitleRevision||r.position.cueIndex!==cueIndex)throw new RuntimeError('bug','Mismatched subtitle cue position.');
      return r.position.positionMs;
    },
    async setSubtitleOffset(sourceId:string,offsetMs:number){const r=await watch({type:'set_subtitle_offset',sourceId,offsetMs});if(r.type!=='source')throw new RuntimeError('bug','Missing source');return r.window;},
    prepareSubtitleAlignment(source:SourceRecord,positionMs:number,direction:SubtitleDirection):Extract<Request,{type:'align_subtitle_offset'}>{
      if(source.subtitleRevision===null)throw new RuntimeError('declined','Select subtitles before adjusting synchronization.');
      return {type:'align_subtitle_offset',sourceId:source.id,subtitleRevision:source.subtitleRevision,
        expectedOffsetRevision:source.subtitleOffsetRevision,positionMs:Math.round(positionMs),direction};
    },
    async alignSubtitleOffset(command:Extract<Request,{type:'align_subtitle_offset'}>){
      const r=await watch(command);
      if(r.type!=='source'||r.window.source.id!==command.sourceId||r.window.source.subtitleRevision!==command.subtitleRevision
        ||r.window.source.subtitleOffsetRevision!==command.expectedOffsetRevision+1)
        throw new RuntimeError('bug','Mismatched subtitle alignment');
      return r.window;
    },
    async sourceTracks(sourceId:string){const r=await watch({type:'source_tracks',sourceId});if(r.type!=='media_tracks'||r.sourceId!==sourceId)throw new RuntimeError('bug','Missing media tracks');return r.tracks;},
    async attachEmbeddedSubtitles(sourceId:string,number:number){const r=await watch({type:'attach_embedded_subtitles',sourceId,number});if(r.type!=='source')throw new RuntimeError('bug','Missing source');return r.window;},
    async setAudioTrack(sourceId:string,ordinal:number|null){const r=await watch({type:'set_audio_track',sourceId,ordinal});if(r.type!=='source')throw new RuntimeError('bug','Missing source');return r.window;},
    async setPlaybackRate(sourceId:string,rate:number){const r=await watch({type:'set_playback_rate',sourceId,rate});if(r.type!=='source')throw new RuntimeError('bug','Missing source');return r.window;},
    async setInspectionTrigger(sourceId:string,trigger:InspectionTrigger){const r=await watch({type:'set_inspection_trigger',sourceId,trigger});if(r.type!=='source')throw new RuntimeError('bug','Missing source');return r.window;},
    async setSourceLanguage(sourceId:string,packageId:string){const r=await watch({type:'set_source_language',sourceId,packageId});if(r.type!=='source')throw new RuntimeError('bug','Missing source');return r.window;},
    async savePosition(sourceId:string,positionMs:number,durationMs:number){const r=await watch({type:'save_position',sourceId,positionMs:Math.round(positionMs),durationMs:Math.round(durationMs)});if(r.type!=='position_saved')throw new RuntimeError('bug','Missing position receipt');},
    async analyzeSource(sourceId:string,positionMs:number){const r=await watch({type:'analyze_source',sourceId,positionMs});if(r.type!=='analysis')throw new RuntimeError('bug','Missing analysis');return r.batch;},
    async analyzeTranscript(sourceId:string,afterIndex:number|null,query:string){const r=await watch({type:'analyze_transcript',sourceId,afterIndex,query});if(r.type!=='analysis')throw new RuntimeError('bug','Missing transcript analysis');return r.batch;},
    async describeLanguage(packageId:string){const r=await watch({type:'describe_language',packageId});if(r.type!=='language')throw new RuntimeError('bug','Missing language description');return r.description;},
    async lookUp(met:MetItem){const r=await watch({type:'look_up',met});if(r.type!=='item'||r.item.packageId!==met.packageId||met.expectedRevision!==null&&r.item.packageRevision!==met.expectedRevision)throw new RuntimeError('bug','Mismatched looked-up word');return r.item;},
    async inspectItems(sourceId:string,subtitleRevision:string,packageRevision:string,words:Candidate[]){
      const r=await watch({type:'inspect_items',sourceId,subtitleRevision,packageRevision,words});
      if(r.type!=='dictionary'||r.batch.sourceId!==sourceId||r.batch.subtitleRevision!==subtitleRevision||r.batch.packageRevision!==packageRevision
        ||r.batch.items.length!==words.length||r.batch.items.some((item,index)=>(item.state==='available'?item.summary.itemId:item.itemId)!==words[index]?.item))
        throw new RuntimeError('bug','Mismatched dictionary batch');
      return r.batch;
    },
    async itemSummaries(packageId:string,packageRevision:string,words:Candidate[]){
      const r=await watch({type:'item_summaries',packageId,packageRevision,words});
      if(r.type!=='item_summaries'||r.packageId!==packageId||r.packageRevision!==packageRevision
        ||r.items.length!==words.length||r.items.some((item,index)=>(item.state==='available'?item.summary.itemId:item.itemId)!==words[index]?.item))
        throw new RuntimeError('bug','Mismatched dictionary batch');
      return r.items;
    },
    async related(query:RelatedQuery,signal?:AbortSignal) {
      const original=structuredClone(query);
      const response=await request({type:'related',query:original},signal);
      if(signal?.aborted)throw cancelled();
      if(response.type!=='related'||!isRelatedPage(response.page)||response.page.center.packageId!==original.met.packageId
        ||original.met.expectedRevision!==null&&response.page.center.packageRevision!==original.met.expectedRevision
        ||original.after!==null&&response.page.next===original.after)
        throw new RuntimeError('bug','Malformed or mismatched related items.');
      return response.page;
    },
    async evidence(query:EvidenceQuery,signal?:AbortSignal) {
      const original=structuredClone(query);
      const response=await request({type:'evidence',query:original},signal);
      if(signal?.aborted)throw cancelled();
      if(response.type!=='evidence'||!isEvidencePage(response.page)||response.page.link!==original.link
        ||original.after!==null&&response.page.items.some(item=>item.id===original.after))
        throw new RuntimeError('bug','Malformed or mismatched evidence.');
      return response.page;
    },
    prepareTap(met:MetItem,link:string,said:TapKind,{environment,thing,cue}:Pick<Tap,'environment'|'thing'|'cue'>):Tap{return {commandId:transport.commandId(),met,link,said,environment,cue,thing,minutesEast:0-new Date().getTimezoneOffset()};},
    /** The same command again is the same meeting. */
    prepareMeeting(meeting:Omit<MeetingReport,'commandId'|'minutesEast'>,commandId=transport.commandId()):MeetingReport{return {...meeting,commandId,minutesEast:0-new Date().getTimezoneOffset()};},
    async meet(meeting:MeetingReport){const r=await watch({type:'meet',meeting});if(r.type!=='met')throw new RuntimeError('bug','Missing meeting receipt');},
    /** A meeting that goes on. It is saved by `meet`, or by `saveKeptMeetings` when the app was ended before that. */
    async keepMeeting(meeting:MeetingReport){const r=await watch({type:'keep_meeting',meeting});if(r.type!=='met')throw new RuntimeError('bug','Missing meeting receipt');},
    async saveKeptMeetings(){const r=await watch({type:'save_kept_meetings'});if(r.type!=='met')throw new RuntimeError('bug','Missing meeting receipt');},
    async tap(tap:Tap){const r=await watch({type:'tap',tap});if(r.type!=='item'||r.item.packageId!==tap.met.packageId)throw new RuntimeError('bug','Missing saved word');return r.item;},
    async snapshot(signal?: AbortSignal): Promise<Snapshot> {
      const response = await request({ type: 'snapshot' }, signal);
      if (response.type !== 'snapshot' || response.snapshot.protocolVersion !== 1) throw new RuntimeError('bug', 'Unsupported native protocol.');
      const view=response.snapshot.viewPreferences;
      if(view!==undefined&&view!==null&&!isViewPreferences(view))
        throw new RuntimeError('bug','Malformed native view preferences.');
      return response.snapshot;
    },
    prepareInlineLevelScale(scaleId:string|null,expectedRevision:number,languageDefault=false):Extract<Request,{type:'save_inline_level_scale'}> {
      if(languageDefault&&scaleId!==null) throw new RuntimeError('bug','A language default carries no scale.');
      return {type:'save_inline_level_scale',scaleId,languageDefault,expectedRevision,commandId:transport.commandId()};
    },
    async saveInlineLevelScale(command:Extract<Request,{type:'save_inline_level_scale'}>):Promise<number> {
      const response=await request(command);
      if(response.type!=='saved'||!Number.isInteger(response.revision)||response.revision!==command.expectedRevision+1)
        throw new RuntimeError('bug','Missing view preference commit receipt.');
      return response.revision;
    },
    prepareStarCollapse(collapse:StarCollapse,expectedRevision:number):Extract<Request,{type:'save_star_collapse'}> {
      return {type:'save_star_collapse',collapse,expectedRevision,commandId:transport.commandId()};
    },
    async saveStarCollapse(command:Extract<Request,{type:'save_star_collapse'}>):Promise<number> {
      const response=await request(command);
      if(response.type!=='saved'||!Number.isInteger(response.revision)||response.revision!==command.expectedRevision+1)
        throw new RuntimeError('bug','Missing view preference commit receipt.');
      return response.revision;
    },
    /** Refused for a language that is not installed. */
    async chooseLearningLanguage(packageId:string):Promise<ViewPreferences> {
      const response=await request({type:'choose_learning_language',packageId});
      if(response.type!=='view_preferences'||!isViewPreferences(response.preferences)||response.preferences.learningLanguage!==packageId)
        throw new RuntimeError('bug','Missing learning language receipt.');
      return response.preferences;
    },
    /** `null` follows the system. */
    async chooseInterfaceLanguage(language:string|null):Promise<ViewPreferences> {
      const response=await request({type:'choose_interface_language',language});
      if(response.type!=='view_preferences'||!isViewPreferences(response.preferences)||response.preferences.interfaceLanguage!==language)
        throw new RuntimeError('bug','Missing interface language receipt.');
      return response.preferences;
    },
    /** What a library said goes into the log beside the profile. If that does not work, the line is lost and nothing else. */
    keepFailure(sentence:string):void {
      void request({type:'keep_failure',sentence:sentence.slice(0,1000)}).catch(()=>{/* It is always answered with a failure. */});
    },
    async showWordMark(environment:Environment,mark:WordMark,shown:boolean):Promise<ViewPreferences> {
      const response=await request({type:'show_word_mark',environment,mark,shown});
      if(response.type!=='view_preferences'||!isViewPreferences(response.preferences)
        ||response.preferences.marks.find(marks=>marks.environment===environment)?.[mark]!==shown)
        throw new RuntimeError('bug','Missing word mark receipt.');
      return response.preferences;
    },
    async showPageRail(shown:boolean):Promise<ViewPreferences> {
      const response=await request({type:'show_page_rail',shown});
      if(response.type!=='view_preferences'||!isViewPreferences(response.preferences)||response.preferences.pageRail!==shown)
        throw new RuntimeError('bug','Missing page rail receipt.');
      return response.preferences;
    },
    async saveTheme(document: ThemeDocument, expectedRevision: number): Promise<number> {
      const response = await request({ type: 'save_theme', document, expectedRevision, commandId: transport.commandId() });
      if (response.type !== 'saved') throw new RuntimeError('bug', 'Missing settings commit receipt.');
      return response.revision;
    },
    async invokePlugin(packageId: string, capability: string, input: unknown): Promise<unknown> {
      const response = await request({ type: 'invoke_plugin', packageId, capability, input });
      if (response.type !== 'plugin_result') throw new RuntimeError('bug', 'Missing plugin result.');
      return response.output;
    },
  };
}
export type RuntimeClient = ReturnType<typeof createRuntimeClient>;

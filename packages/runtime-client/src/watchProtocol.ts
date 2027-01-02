import { isFailure } from './errors';
import { isPlaybackRate } from './sourceProtocol';
import type { AnalyzedToken, CollectionDescription, Example, ItemSummary, KnowledgeState, LinkState, KnownItem, RelatedPage, PackageInstallStatus, Response } from '@mlearn/contracts';
type RecordValue = Record<string, unknown>;
function object(v: unknown): v is RecordValue { return !!v && typeof v === 'object' && !Array.isArray(v); }
const string = (v: unknown): v is string => typeof v === 'string' && v.length <= 32768;
const integer = (v: unknown): v is number => Number.isInteger(v) && Number(v) >= 0 && Number(v) <= 4294967295;
const optionalString = (v: unknown) => v === null || string(v);
const optionalBoolean = (v: unknown) => v === null || typeof v === 'boolean';
function list(v: unknown, limit: number, guard: (v: unknown) => boolean): boolean { return Array.isArray(v) && v.length <= limit && v.every(guard); }
function source(v: unknown): boolean { return object(v) && ['id','title','mediaPath','mediaRevision','packageId','packageVersion'].every(k=>string(v[k])) && optionalString(v.subtitlePath) && optionalString(v.subtitleRevision) && integer(v.positionMs) && integer(v.durationMs) && integer(v.subtitleOffsetRevision) && Number.isInteger(v.subtitleOffsetMs) && Math.abs(Number(v.subtitleOffsetMs))<=86400000 && isPlaybackRate(v.playbackRate) && typeof v.inspectionTrigger==='string' && ['click','immediate','delayed','modifier'].includes(v.inspectionTrigger) && (v.audioTrack===undefined||v.audioTrack===null||integer(v.audioTrack)); }
function mediaTrack(v: unknown): boolean {
 return object(v)&&['audio','subtitles'].includes(String(v.kind))&&integer(v.ordinal)&&integer(v.number)&&optionalString(v.language)&&optionalString(v.name)
  &&typeof v.default==='boolean'&&['available','image_subtitles','unsupported_codec'].includes(String(v.availability));
}
function cue(v: unknown): boolean { return object(v) && integer(v.index) && integer(v.startMs) && integer(v.endMs) && Number(v.endMs)>Number(v.startMs) && string(v.text); }
function levelMetadata(v: unknown): boolean {
 return object(v)&&string(v.scaleId)&&v.scaleId.includes(':')&&v.scaleId.length<=512
  &&string(v.level)&&v.level.length>0&&v.level.length<=128&&string(v.label)&&v.label.length>0&&v.label.length<=512
  &&integer(v.rank)
  &&string(v.attribution)&&v.attribution.length>0&&v.attribution.length<=2048;
}
function inlineLevel(v: unknown): boolean {
 return levelMetadata(v)&&object(v)&&Number(v.rank)>=1&&Number(v.rank)<=7;
}
export function isCollectionDescription(v: unknown): v is CollectionDescription {
 if(!object(v))return false;
 const abilities=v.abilities;
 const label=(value:unknown)=>object(value)&&string(value.id)&&value.id.includes(':')&&value.id.length<=512
  &&string(value.label)&&value.label.length>0&&value.label.length<=256
  &&(value.color===null||string(value.color)&&value.color.length>0&&value.color.length<=64)
  &&string(value.attribution)&&value.attribution.length>0&&value.attribution.length<=2048;
 return list(abilities,32,ability)&&Array.isArray(abilities)&&abilities.length>0
  &&(v.wordSyncAbilities===undefined||v.wordSyncAbilities===null
   ||Array.isArray(v.wordSyncAbilities)&&list(v.wordSyncAbilities,32,id=>string(id)&&id.length>0&&id.length<=512)
    &&new Set(v.wordSyncAbilities).size===v.wordSyncAbilities.length
    &&v.wordSyncAbilities.every(id=>abilities.some(value=>object(value)&&value.id===id)))
  &&list(v.kinds,64,label)&&Array.isArray(v.kinds)&&v.kinds.length>0&&list(v.scopes,128,label)
  &&list(v.levels,256,level=>levelMetadata(level)&&object(level)&&string(level.label)&&level.label.length<=256)
  &&new TextEncoder().encode(JSON.stringify(v)).length<=65536;
}
function levelScale(v: unknown): boolean {
 return object(v)&&string(v.id)&&v.id.includes(':')&&v.id.length<=512
  &&string(v.label)&&v.label.length>0&&v.label.length<=128
  &&string(v.attribution)&&v.attribution.length>0&&v.attribution.length<=2048;
}
function packageSummary(v: unknown): boolean { return object(v) && string(v.id) && string(v.version) && list(v.capabilities,64,string); }
export function isPackageInstallStatus(v: unknown, maximumBytes = 272629760): v is PackageInstallStatus {
 const bytes = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 && value <= maximumBytes;
 if(!object(v)||!object(v.command)||!string(v.command.commandId)||v.command.commandId.length<1||v.command.commandId.length>128||!string(v.command.packageId)||v.command.packageId.length<1||v.command.packageId.length>128)return false;
 if(!bytes(v.downloadedBytes)||v.failure!==null&&!isFailure(v.failure))return false;
 if(v.totalBytes===null){if(v.downloadedBytes!==0)return false;}
 else if(!bytes(v.totalBytes)||v.downloadedBytes>v.totalBytes)return false;
 switch(v.phase){
 case 'downloading':case 'failed':case 'cancelled':return true;
 case 'validating':case 'succeeded':return v.totalBytes!==null&&v.downloadedBytes===v.totalBytes;
 default:return false;
 }
}
function candidate(v: unknown): boolean { return object(v) && string(v.item) && list(v.seen,16,string) && (v.hints===undefined||list(v.hints,16,string)) && optionalString(v.link); }
function tokenContent(v: unknown): boolean { return object(v) && (v.kind==='text' || v.kind==='no_entry' || v.kind==='word' && list(v.candidates,128,candidate) && (v.candidates as unknown[]).length>0); }
function token(v: unknown): boolean { return object(v) && integer(v.start) && integer(v.end) && Number(v.end)>Number(v.start) && string(v.text) && tokenContent(v.content) && (v.nearbyMeaning===undefined||optionalBoolean(v.nearbyMeaning)) && (v.notStudied===undefined||typeof v.notStudied==='boolean'); }
export function isAnalyzedToken(value: unknown): value is AnalyzedToken {
 return token(value)&&object(value)&&typeof value.text==='string'&&presentation(value.presentation,value.text);
}
function presentation(v: unknown, text: string): boolean {
 if(v===undefined||v===null)return true;
 if(!object(v))return false;
 const namespaced=(id:unknown)=>string(id)&&id.includes(':')&&id.length<=512;
 const color=(c:unknown)=>c===null||typeof c==='string'&&/^#[0-9a-f]{6}$/i.test(c);
 const attribution=(a:unknown)=>string(a)&&a.length>0&&a.length<=2048;
 return JSON.stringify(v).length<=8192
  &&list(v.readings,16,r=>object(r)&&integer(r.start)&&integer(r.end)&&Number(r.end)>Number(r.start)
   &&Number(r.end)<=text.length*4&&string(r.text)&&r.text.length>0&&r.text.length<=512&&attribution(r.attribution)
   &&(r.base===undefined||r.base===null||string(r.base)&&r.base.length>0&&r.base.length<=512))
  &&list(v.labels,16,l=>object(l)&&namespaced(l.id)&&string(l.label)&&l.label.length>0&&l.label.length<=512&&color(l.color)&&attribution(l.attribution))
  &&(v.levels===undefined||v.levels===null||list(v.levels,16,inlineLevel))
  &&list(v.contours,16,c=>object(c)&&namespaced(c.id)&&string(c.reading)&&c.reading.length>0&&string(c.label)
   &&color(c.color)&&attribution(c.attribution)&&(c.followingHeight===null||typeof c.followingHeight==='number'&&Number.isFinite(c.followingHeight)&&c.followingHeight>=0&&c.followingHeight<=1)
   &&list(c.units,64,u=>object(u)&&string(u.text)&&u.text.length>0&&u.text.length<=32&&typeof u.height==='number'&&Number.isFinite(u.height)&&u.height>=0&&u.height<=1)
   &&Array.isArray(c.units)&&c.units.length>0);
}
function dictionaryItem(item: unknown): boolean {
  return object(item) && (item.state === 'unavailable' && string(item.itemId) && isFailure(item.failure)
    || item.state === 'available' && isItemSummary(item.summary));
}
export function isItemSummary(v: unknown): v is ItemSummary {
 return object(v)&&string(v.itemId)&&string(v.title)&&optionalString(v.sound)&&optionalString(v.reading)
  &&list(v.meaning,128,string)&&presentation(v.presentation,v.title);
}
const knowledgeStates=['untracked','known','unknown','inferred_known','inferred_unknown'];
export const isKnowledgeState=(v:unknown):v is KnowledgeState=>typeof v==='string'&&knowledgeStates.includes(v);
export function isLinkState(v:unknown):v is LinkState{return object(v)&&string(v.link)&&isKnowledgeState(v.state);}
function shown(v:unknown):boolean{return object(v)&&string(v.ch)&&string(v.v);}
/** Where the word stands in the sentence: places in its UTF-8 bytes, one after the other. */
const places=(v:unknown,size:number)=>{let end=0;return list(v,64,place=>Array.isArray(place)&&place.length===2&&place.every(Number.isInteger)
  &&place[0]>=end&&place[1]>place[0]&&(end=place[1])<=size);};
export function isExample(v: unknown): v is Example {
 return object(v) && string(v.text) && places(v.word,new TextEncoder().encode(v.text).length) && optionalString(v.means) && optionalString(v.by);
}
function sense(v: unknown): boolean {
 return object(v) && string(v.dot) && string(v.heading) && list(v.labels,32,string) && list(v.notes,32,string)
  && string(v.language) && optionalString(v.from) && list(v.examples,64,isExample)
  && list(v.texts,128,string) && Array.isArray(v.texts) && v.texts.length>0;
}
function knownItem(v:unknown):boolean{
 return object(v)&&string(v.packageId)&&string(v.packageVersion)&&revision(v.packageRevision)&&object(v.item)&&string(v.item.item)&&string(v.item.label)
  &&Array.isArray(v.item.shown)&&v.item.shown.length>0&&list(v.item.shown,8,shown)&&list(v.item.links,256,link=>object(link)&&string(link.link)&&string(link.kind)&&object(link.ends))
  &&object(v.item.main)&&Object.values(v.item.main).every(string)&&string(v.item.attribution)
  &&(v.item.senses===undefined||list(v.item.senses,128,sense))&&presentation(v.item.presentation,String((v.item.shown[0] as RecordValue).v))
  &&object(v.sounds)&&[v.sounds.shown,v.sounds.reading,v.sounds.spoken].every(optionalString)&&list(v.states,1024,isLinkState)&&list(v.said,1024,string)
  &&list(v.meant,128,links=>object(links)&&Object.values(links).every(string))&&(v.meant as unknown[]).length===(Array.isArray(v.item.senses)?v.item.senses.length:0);
}
function fact(v:unknown):boolean{return object(v)&&string(v.label)&&string(v.attribution)&&list(v.values,256,string);}
export function isRelatedPage(v:unknown):v is RelatedPage{
 if(!object(v)||!knownItem(v.center)||!list(v.related,64,knownItem)||!optionalString(v.next)
  ||!list(v.bridges,1024,b=>object(b)&&string(b.label)&&string(b.from)&&string(b.to)))return false;
 const items=[v.center,...v.related as unknown[]] as KnownItem[];
 return items.every(({packageId,packageRevision,item})=>packageId===items[0].packageId&&packageRevision===items[0].packageRevision
  &&(item.facts===undefined||list(item.facts,16,fact)));
}
function ability(v:unknown):boolean{return object(v)&&string(v.id)&&string(v.label)&&string(v.kind)&&string(v.end);}
const revision=(v:unknown)=>typeof v==='string'&&/^[a-f0-9]{64}$/.test(v);
/** Structure validation at the native JSON transport boundary, not a TypeScript cast. */
export function isWatchResponse(v: unknown): v is Response {
 if(!object(v))return false;
 switch(v.type){
 case 'sources':return list(v.sources,20,source);
 case 'packages':return list(v.packages,64,packageSummary);
 case 'installed':return packageSummary(v.package);
 case 'met':return true;
 case 'package_removed':return typeof v.packageId==='string';
 case 'package_install_status':return v.status===null||isPackageInstallStatus(v.status);
 case 'media_tracks':return string(v.sourceId)&&list(v.tracks,64,mediaTrack);
 case 'source':return object(v.window) && source(v.window.source) && integer(v.window.totalCues) && list(v.window.cues,16,cue);
 case 'transcript':return object(v.page) && string(v.page.sourceId) && string(v.page.subtitleRevision) && list(v.page.cues,16,cue) && (v.page.nextIndex===null||integer(v.page.nextIndex));
 case 'cue_position':return object(v.position) && string(v.position.sourceId) && string(v.position.subtitleRevision) && integer(v.position.cueIndex) && integer(v.position.positionMs);
 case 'position_saved':return true;
 case 'language':return object(v.description) && string(v.description.language) && string(v.description.label) && string(v.description.attribution) && Array.isArray(v.description.abilities) && v.description.abilities.length>0 && list(v.description.abilities,64,ability)
  &&(v.description.levelScales===undefined||v.description.levelScales===null||list(v.description.levelScales,16,levelScale))
  &&(v.description.catalog===undefined||v.description.catalog===null||isCollectionDescription(v.description.catalog));
 case 'dictionary':return object(v.batch)&&['sourceId','subtitleRevision','packageId','packageVersion'].every(k=>string((v.batch as RecordValue)[k]))
  &&revision(v.batch.packageRevision)&&list(v.batch.items,6,dictionaryItem);
 case 'item_summaries':return string(v.packageId)&&revision(v.packageRevision)&&list(v.items,6,dictionaryItem);
 case 'item':return knownItem(v.item);
 case 'analysis':return object(v.batch) && ['sourceId','subtitleRevision','packageId','packageVersion'].every(k=>string((v.batch as RecordValue)[k])) && revision(v.batch.packageRevision) && list(v.batch.annotations,8192,a=>object(a)&&integer(a.cueIndex)&&integer(a.tokenStart)&&string(a.status)) && list(v.batch.cues,16,a=>object(a)&&cue(a.cue)&&list(a.tokens,512,isAnalyzedToken));
 default:return false;
 }
}

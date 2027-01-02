import {test} from 'node:test';import assert from 'node:assert/strict';
import {isWatchResponse} from '../src/watchProtocol';
import {createRuntimeClient} from '../src/client';
import {knownItem,metItem} from './boundedReadFixture';
test('bounded JSON is validated instead of trusting a response discriminator',()=>{
 assert.equal(isWatchResponse({type:'source',window:{source:{id:'fake'},cues:[],totalCues:0}}),false);
 assert.equal(isWatchResponse({type:'item',item:knownItem}),true);
 assert.equal(isWatchResponse({type:'item',item:{...knownItem,states:[{link:'target>meaning',state:'claimed_known'}]}}),false);
 assert.equal(isWatchResponse({type:'item',item:{...knownItem,states:new Array(1025).fill(knownItem.states[0])}}),false);
});
test('transcript admission stays bounded and retains untouched source coordinates',()=>{
 const cue={index:7,startMs:1000,endMs:2000,text:' e\u0301 日本語\n%_'};
 const page={sourceId:'source',subtitleRevision:'revision',cues:[cue],nextIndex:7};
 assert.equal(isWatchResponse({type:'transcript',page}),true);
 assert.equal(isWatchResponse({type:'transcript',page:{...page,cues:Array(17).fill(cue)}}),false);
 assert.equal(isWatchResponse({type:'transcript',page:{...page,nextIndex:-1}}),false);
});
test('meanings of a word remain bounded typed values at transport admission',()=>{
 const sense={ dot: 'sense:noun', heading: 'noun', labels: ['source taxonomy'], texts: ['one; intact gloss','second gloss'],examples:[{text:'Über die Brücke',word:[[10,17]],means:null,by:null}],notes:[],language:'en',from:null};
 const reply=(senses:unknown)=>isWatchResponse({type:'item',item:{...knownItem,meant:Array.isArray(senses)?senses.map(()=>({})):[],item:{...knownItem.item,senses}}});
 assert.equal(reply([sense]),true);
 assert.equal(reply([]),true);
 assert.equal(reply([{...sense,texts:'flattened'}]),false);
 // "Brücke" has seven bytes. A place outside the sentence, or one before the last one, is refused.
 for(const word of [[[10,99]],[[17,10]],[[10,17],[0,4]]]) assert.equal(reply([{...sense,examples:[{...sense.examples[0],word}]}]),false,JSON.stringify(word));
 assert.equal(reply(new Array(129).fill(sense)),false);
});
test('retry keeps the admitted tap identity and exact payload',async()=>{
 const requests:string[]=[];let attempt=0;
 const client=createRuntimeClient({commandId:()=> 'same-command',execute:async(raw)=>{requests.push(raw);if(attempt++===0)throw new Error('connection lost after commit');return JSON.stringify({type:'item',item:knownItem});}});
 const tap=client.prepareTap(metItem,'target>meaning','known',{environment:'watch',thing:{place:[0,4],candidates:[],scaffolds:['meaning_beside']},cue:[{ch:'text',v:'word'}]});
 assert.equal(tap.environment,'watch');assert.deepEqual(tap.thing.scaffolds,['meaning_beside']);
 await assert.rejects(client.tap(tap));assert.deepEqual(await client.tap(tap),knownItem);assert.equal(requests[0],requests[1]);
 assert.equal(tap.commandId,'same-command');assert.deepEqual(JSON.parse(requests[0]),{type:'tap',tap});
});
test('cancelling a queued source request prevents transport admission and stale publication',async()=>{
 let unblock:()=>void=()=>{};const gate=new Promise<void>(resolve=>{unblock=resolve;});const admitted:string[]=[];let cancellations=0;
 const client=createRuntimeClient({commandId:()=> 'id',cancelSourceOpen:async()=>{cancellations++;},execute:async(raw)=>{const request=JSON.parse(raw);admitted.push(request.type);await gate;return JSON.stringify({type:'sources',sources:[]});}});
 const first=client.recentSources();const opening=client.resumeSource('source');const failure=assert.rejects(opening,/cancelled/);
 await client.cancelSourceOpen();unblock();await first;await failure;assert.deepEqual(admitted,['recent_sources']);assert.equal(cancellations,1);
});
test('cancellation rejects obsolete analysis without discarding an admitted checkpoint',{timeout:5000},async()=>{
 let release!:()=>void;let entered!:()=>void;
 const gate=new Promise<void>(resolve=>{release=resolve;});
 const started=new Promise<void>(resolve=>{entered=resolve;});
 const client=createRuntimeClient({
  commandId:()=> 'analysis-epoch',cancelSourceOpen:async()=>{},
  execute:async raw=>{
   const command:unknown=JSON.parse(raw);
   assert.ok(command&&typeof command==='object'&&'type'in command);
   if(command.type==='save_position'){entered();await gate;return JSON.stringify({type:'position_saved'});}
   assert.equal(command.type,'analyze_source');
   assert.ok('sourceId'in command&&typeof command.sourceId==='string');
   return JSON.stringify({type:'analysis',batch:{sourceId:command.sourceId,subtitleRevision:'revision',packageId:'package',packageVersion:'1',packageRevision:'a'.repeat(64),cues:[],annotations:[]}});
  }
 });
 const checkpoint=client.savePosition('old',0,30000);await started;
 const obsolete=client.analyzeSource('old',0);
 const rejected=assert.rejects(obsolete,{ failure: { kind: 'cancelled' } });
 await client.cancelSourceOpen();release();
 await checkpoint;await rejected;
 assert.equal((await client.analyzeSource('new',0)).sourceId,'new');
});
test('source and transcript display work share the latest desired read without blocking checkpoints',{timeout:5000},async()=>{
 let release!:()=>void;let entered!:()=>void;
 const gate=new Promise<void>(resolve=>{release=resolve;});
 const started=new Promise<void>(resolve=>{entered=resolve;});
 const positions:number[]=[];
 const client=createRuntimeClient({commandId:()=> 'bounded-display',execute:async raw=>{
  const command:unknown=JSON.parse(raw);
  assert.ok(command&&typeof command==='object'&&'type'in command);
  if(command.type==='save_position')return JSON.stringify({type:'position_saved'});
  assert.equal(command.type,'analyze_source');
  assert.ok('positionMs'in command&&typeof command.positionMs==='number');
  positions.push(command.positionMs);
  if(command.positionMs===0){entered();await gate;}
  return JSON.stringify({type:'analysis',batch:{sourceId:'source',subtitleRevision:'revision',packageId:'package',packageVersion:'1',packageRevision:'a'.repeat(64),cues:[],annotations:[]}});
 }});
 const first=client.analyzeSource('source',0);await started;
 const second=client.analyzeTranscript('source',null,'came');
 const superseded=assert.rejects(second,{ failure: { kind: 'cancelled' } });
 const latest=client.analyzeSource('source',4000);
 try{await client.savePosition('source',4000,30000);await superseded;assert.deepEqual(positions,[0]);}
 finally{release();}
 await first;await latest;assert.deepEqual(positions,[0,4000]);
});
test('old source cleanup cannot cancel its replacement session',async()=>{
 let cancellations=0;
 const client=createRuntimeClient({commandId:()=> 'session',cancelSourceOpen:async()=>{cancellations++;},execute:async()=>JSON.stringify({type:'position_saved'})});
 const old=client.beginSourceSession();await old.ready;
 const current=client.beginSourceSession();await current.ready;
 await old.cancel();
 assert.equal(old.isCurrent(),false);assert.equal(current.isCurrent(),true);assert.equal(cancellations,2);
 await current.cancel();assert.equal(current.isCurrent(),false);assert.equal(cancellations,3);
});
test('source cancellation drops queued Inspector lookups without dropping durable writes',{timeout:5000},async()=>{
 for(const lookup of [
  (client:ReturnType<typeof createRuntimeClient>)=>client.lookUp(metItem),
  (client:ReturnType<typeof createRuntimeClient>)=>client.inspectItems('source','subtitles','a'.repeat(64),[{item:'target',seen:[],link:null}]),
 ]){
  let release!:()=>void;let entered!:()=>void;
  const gate=new Promise<void>(resolve=>{release=resolve;});
  const started=new Promise<void>(resolve=>{entered=resolve;});
  const admitted:string[]=[];
  const client=createRuntimeClient({commandId:()=> 'inspection-epoch',cancelSourceOpen:async()=>{},execute:async raw=>{
   const command:unknown=JSON.parse(raw);
   assert.ok(command&&typeof command==='object'&&'type'in command&&typeof command.type==='string');
   admitted.push(command.type);
   if(command.type!=='save_position')throw new Error('Obsolete lookup reached native transport');
   entered();await gate;return JSON.stringify({type:'position_saved'});
  }});
  const checkpoint=client.savePosition('source',4000,30000);await started;
  const obsolete=lookup(client);
  const rejected=assert.rejects(obsolete,{ failure: { kind: 'cancelled' } });
  try{await client.cancelSourceOpen();}finally{release();}
  await checkpoint;await rejected;
  assert.deepEqual(admitted,['save_position']);
 }
});
test('linguistic transport rejects executable colors and excessive nested pronunciation data',()=>{
 const presentation={readings:[],labels:[{id:'p:level',label:'Level A',color:'#00b84a',attribution:'Vocabulary list'}],
  contours:[{id:'p:pattern-a',reading:'ab',units:[{text:'a',height:0},{text:'b',height:1}],followingHeight:0,label:'Pattern A',color:null,attribution:'Dictionary'}]};
 const response={type:'dictionary',batch:{sourceId:'s',subtitleRevision:'r',packageId:'p',packageVersion:'1',packageRevision:'a'.repeat(64),
  items:[{state:'available',summary:{itemId:'t',title:'ab',sound:'ab',reading:'ab',meaning: ['meaning'], presentation}}]}};
 assert.equal(isWatchResponse(response),true);
 const unsafe=structuredClone(response);unsafe.batch.items[0].summary.presentation.labels[0].color='url(unsafe)';
 assert.equal(isWatchResponse(unsafe),false);
 const oversized=structuredClone(response);oversized.batch.items[0].summary.presentation.contours[0].units=Array(65).fill({text:'a',height:0});
 assert.equal(isWatchResponse(oversized),false);
 const tooManyPatterns=structuredClone(response);tooManyPatterns.batch.items[0].summary.presentation.contours=Array(17).fill(presentation.contours[0]);
 assert.equal(isWatchResponse(tooManyPatterns),false);
 assert.equal(isWatchResponse({...response,batch:{...response.batch,items:Array(7).fill(response.batch.items[0])}}),false);
});

 test('multiple curriculum display values remain independent bounded metadata',()=>{
  const levels=[
   {scaleId:'p:exam',level:'stage-one',label:'Stage One',rank:4,attribution:'Exam author'},
   {scaleId:'p:course',level:'lesson-3',label:'Lesson 3',rank:2,attribution:'University'},
  ];
  const token={start:0,end:4,text:'word',content:{kind:'word',candidates:[{item:'t',seen:[],link:'t>meaning'}]},presentation:{readings:[],labels:[],contours:[],levels}};
  const batch={sourceId:'s',subtitleRevision:'r',packageId:'p',packageVersion:'1',packageRevision:'a'.repeat(64),
   cues:[{cue:{index:0,startMs:0,endMs:1000,text:'word'},tokens:[token]}],annotations:[]};
  const response={type:'analysis',batch};
  assert.equal(isWatchResponse(response),true);
  assert.deepEqual(response.batch.cues[0].tokens[0].presentation.levels,levels);
  for(const [hints,valid] of [[['of the package'],true],['of the package',false],[[1],false]] as const){
   const hinted={...token,content:{kind:'word',candidates:[{...token.content.candidates[0],hints}]}};
   assert.equal(isWatchResponse({...response,batch:{...batch,cues:[{...batch.cues[0],tokens:[hinted]}]}}),valid);
  }
  for(const rank of [0,8,1.5]){
   const invalid=structuredClone(response);
   invalid.batch.cues[0].tokens[0].presentation.levels[0].rank=rank;
   assert.equal(isWatchResponse(invalid),false);
  }
 });
test('dictionary batches reject mismatched source and target identities',async()=>{
 const revision='a'.repeat(64);
 const client=createRuntimeClient({commandId:()=> 'dictionary',execute:async()=>JSON.stringify({type:'dictionary',
  batch:{sourceId:'source',subtitleRevision:'r',packageId:'p',packageVersion:'1',packageRevision:revision,
   items:[{state:'unavailable',itemId:'other',failure:{kind:'missing',what:'word'}}]}})});
 await assert.rejects(client.inspectItems('source','r',revision,[{item:'target',seen:[],link:null}]),{ failure: { kind: 'bug', number: null } });
 await assert.rejects(client.inspectItems('replacement','r',revision,[{item:'other',seen:[],link:null}]),{ failure: { kind: 'bug', number: null } });
});
test('optional source bases and nearby meaning eligibility remain typed bounded projections',()=>{
 const token={start:0,end:12,text:'a(reading)',content:{kind:'word',candidates:[{item:'t',seen:[],link:null}]},nearbyMeaning:false,
  presentation:{readings:[{start:0,end:12,text:'reading',base:'a',attribution:'Package'}],labels:[],contours:[]}};
 const batch={sourceId:'s',subtitleRevision:'r',packageId:'p',packageVersion:'1',packageRevision:'a'.repeat(64),
  cues:[{cue:{index:0,startMs:0,endMs:1000,text:token.text},tokens:[token]}],annotations:[]};
 const response={type:'analysis',batch};
 assert.equal(isWatchResponse(response),true);
 for(const nearbyMeaning of [true,null,undefined])assert.equal(isWatchResponse({...response,batch:{...batch,
  cues:[{...batch.cues[0],tokens:[{...token,nearbyMeaning}]}]}}),true);
 assert.equal(isWatchResponse({...response,batch:{...batch,cues:[{...batch.cues[0],tokens:[{...token,nearbyMeaning:'yes'}]}]}}),false);
 for(const base of ['',42,'a'.repeat(513)])assert.equal(isWatchResponse({...response,batch:{...batch,cues:[{...batch.cues[0],
  tokens:[{...token,presentation:{...token.presentation,readings:[{...token.presentation.readings[0],base}]}}]}]}}),false);
});

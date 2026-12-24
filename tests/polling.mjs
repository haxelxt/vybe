import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
const read=file=>readFileSync(file,'utf8');

test('stesse chiavi per italiano e inglese su web e Android',()=>{
 const web=lang=>Object.keys(JSON.parse(read('web/locales/'+lang+'.json'))).sort();
 assert.deepEqual(web('it'),web('en'));
 const android=suffix=>Array.from(read('android/src/main/res/values'+suffix+'/strings.xml')
  .matchAll(/<string name="([^"]+)"/g),m=>m[1]).sort();
 assert.ok(android('').length>0);
 assert.deepEqual(android(''),android('-it'));
});

test('una sola lettura in corso, azione prevalente anche su risposta obsoleta',async()=>{
 const calls=[],updates=[];
 const ctx={location:{pathname:'/',search:'?room=ABCDEF12'},localStorage:{getItem:()=>'{"token":"abc"}'},
  URLSearchParams,AbortSignal,AbortController,document:{hidden:false},$:()=>({}),
  fetch:(path,opts)=>new Promise(resolve=>calls.push({path,opts,reply:()=>resolve({ok:true,json:async()=>1})})),
  updates};
 runInNewContext(read('web/app.js').replace(/init\(\);\s*$/,'render=x=>updates.push(x);'),ctx);
 const pending=ctx.refresh();
 await ctx.refresh();
 assert.equal(calls.length,1);
 assert.equal(calls[0].opts.headers.Authorization,'Bearer abc');
 await ctx.action(async()=>updates.push(2));
 assert.ok(calls[0].opts.signal.aborted);
 calls[0].reply();
 await pending;
 assert.deepEqual(updates,[2]);
});

test('una stanza scaduta elimina solo il proprio token e tutela una nuova sessione',()=>{
 for(const replaced of [false,true]){
  const key='vybe.room.ABCDEF12';
  const data=new Map([[key,JSON.stringify({code:'ABCDEF12',token:'old'})],['vybe.room.12345678','other']]);
  const ctx={location:{pathname:'/',search:'?room=ABCDEF12'},URLSearchParams,
   localStorage:{getItem:k=>data.get(k),removeItem:k=>data.delete(k)},
   document:{querySelectorAll:()=>[]},$:()=>({replaceChildren(){}}),messages:{ROOM_EXPIRED:'closed'},t:k=>k};
  runInNewContext(read('web/app.js').replace(/init\(\);\s*$/,''),ctx);
  if(replaced)data.set(key,JSON.stringify({code:'ABCDEF12',token:'new'}));
  ctx.report(new Error('ROOM_EXPIRED'));
  assert.equal(data.get('vybe.room.12345678'),'other');
  assert.equal(data.has(key),replaced);
  if(replaced)assert.equal(JSON.parse(data.get(key)).token,'new');
 }
});

test('scoperta distinta per stanza con i soli metadati della prima copia',()=>{
 const storage={getItem(key){return this[key]??null},setItem(key,value){this[key]=value}};
 const ctx={storage};
 runInNewContext(read('web/discoveries.js'),ctx);
 const source={title:'Intro',artist:'The xx',cover:2,nickname:'Leo',ref:'SECRET',noted:true};
 assert.equal(ctx.rememberTrack(source,'Friday'),'savedTrack');
 const original=JSON.stringify(storage);
 assert.ok(!original.includes('Leo')&&!original.includes('SECRET'));
 source.cover=5;
 assert.equal(ctx.rememberTrack(source,'Friday'),'alreadySaved');
 assert.equal(JSON.stringify(storage),original);
 assert.equal(ctx.rememberTrack(source,'Saturday'),'savedTrack');
 source.title='Altro';
 const saved=ctx.savedTracks().find(x=>x.item.room==='Friday').item;
 assert.deepEqual(JSON.parse(JSON.stringify(saved)),{title:'Intro',artist:'The xx',cover:2,room:'Friday',date:saved.date});
 assert.equal(ctx.savedTracks().length,2);
});

test('una nota rifiutata non crea una scoperta',async()=>{
 const nodes=new Map();
 const ctx={location:{pathname:'/',search:''},URLSearchParams,localStorage:{},
  $:selector=>{
   if(!nodes.has(selector))nodes.set(selector,{close(){},showModal(){},replaceChildren(){}});
   return nodes.get(selector);
  },
  t:k=>k,saves:0};
 runInNewContext(read('web/app.js').replace(/init\(\);\s*$/,`
  view={me:{song:{title:'Intro'},listen:'stale'}};
  snippet=()=>null;
  action=fn=>fn();
  api=async()=>{throw new Error('YOUR_SONG_CHANGED')};
  globalThis.saveDiscovery=()=>saves++;
 `),ctx);
 ctx.confirmNote({title:'Outro',ref:'track'});
 await assert.rejects(ctx.$('#sendNote').onclick(),/YOUR_SONG_CHANGED/);
 assert.equal(ctx.saves,0);
});

test('un errore di archiviazione lascia visibile la conferma della nota',()=>{
 const feedback=['sentOK'];
 const ctx={storage:{getItem:()=>null,setItem(){throw Error('quota')}},
  $:()=>({append:msg=>feedback.push(msg.trim())}),t:key=>key};
 runInNewContext(read('web/discoveries.js'),ctx);
 ctx.saveDiscovery({title:'Intro',artist:'The xx',cover:2},'Friday');
 assert.deepEqual(feedback,['sentOK','saveFailed']);
});

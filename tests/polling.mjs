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

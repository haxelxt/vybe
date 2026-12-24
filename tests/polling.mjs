import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
import {setImmediate as tick} from 'node:timers/promises';

function client(){
 const calls=[], elements={};
 const el=s=>elements[s]??={dataset:{}};
 let poll,timeout;
 const ctx={
  document:{querySelector:el,querySelectorAll:()=>[],addEventListener(){}},
  location:{search:''},URLSearchParams,AbortController,clearTimeout,
  setTimeout(fn){timeout=fn},
  setInterval(fn){poll=fn},
  fetch(url,options){
   return new Promise(resolve=>calls.push({url,options,
    reply:title=>resolve({ok:true,json:async()=>({song:{title},hearts:[]})})}));
  }
 };
 runInNewContext(readFileSync('web/app.js','utf8')+
  '\nrender=()=>{globalThis.title=view.song.title}',ctx);
 return {ctx,calls,poll,expire:()=>timeout(),range:()=>el('.ranges').onclick({target:{dataset:{radius:'20'}}})};
}

test('la lettura lenta supera due intervalli',async()=>{
 const {calls,poll,ctx}=client();
 poll(); poll();
 calls[0].reply('Lenta');
 await tick();
 assert.equal(calls.length,1);
 assert.equal(ctx.title,'Lenta');
});

test('azioni in coda e cambio raggio durante la prima',async()=>{
 const {calls,ctx,range}=client();
 ctx.sync({action:'reset_position'});
 await tick();
 ctx.sync({action:'move',x:1,y:2});
 range();
 calls[1].reply('Prima');
 await tick();
 assert.equal(calls[2]?.options.method,'POST');
 calls[2].reply('Seconda');
 await tick();
 const last=calls.at(-1);
 assert.match(last.url,/radius=20$/);
 if(last!==calls[2])last.reply('Seconda');
 await tick();
 calls[0].reply('Vecchia');
 await tick();
 assert.equal(ctx.title,'Seconda');
});

test('la richiesta bloccata viene interrotta',()=>{
 const {calls,expire}=client();
 expire();
 assert.ok(calls[0].options.signal.aborted);
});

// Telefoni finti che parlano al server locale come l'app Android.
//   node tests/simula.mjs            demo continua, da guardare nel browser (Ctrl+C per uscire)
//   node tests/simula.mjs 60         la stessa demo, per 60 secondi
//   node tests/simula.mjs --prova    prova automatica su un server isolato
import {spawn,execFileSync} from 'node:child_process';
import {once} from 'node:events';
import {createHash} from 'node:crypto';
import {createInterface} from 'node:readline';
import assert from 'node:assert/strict';
import {fileURLToPath} from 'node:url';
import {setTimeout as wait} from 'node:timers/promises';

const HEARTBEAT=45000; // Come in Bridge.java.
const NEARBY=3000; // Come in Around.java.
// Dove tests/emulatore.mjs mette i suoi telefoni.
export const here={lat:45.4642,lon:9.19};
export const north=meters=>({...here,lat:here.lat+meters/111195});
const names=['Ada','Leo','Nova','Echo','Mina','Teo'];
const songs=[['Midnight City','M83'],['Intro','The xx'],['Teardrop','Massive Attack'],['Around the World','Daft Punk'],
 ['La cura','Franco Battiato'],['Paranoid Android','Radiohead'],['Centro di gravità permanente','Franco Battiato'],
 ['Dreams','Fleetwood Mac'],['Hyperballad','Björk'],['Redbone','Childish Gambino']]
 .map(([title,artist])=>({title,artist}));

async function startServer(dir,port){
 execFileSync('cargo',['build','--locked','--target-dir',dir],{stdio:'inherit'});
 const server=spawn(dir+'/debug/vybe'+(process.platform==='win32'?'.exe':''),[],
  {env:{...process.env,VYBE_PORT:port},windowsHide:true,stdio:['ignore','pipe','inherit']});
 const stopped=once(server,'exit');
 const [line]=await Promise.race([once(createInterface({input:server.stdout}),'line'),stopped]);
 const url=String(line).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
 if(!url)throw Error('Il server non si è avviato');
 return {url,stop:async()=>{server.kill();await stopped}};
}

// Una credenziale stabile per telefono, chiaramente finta.
export const phone=(url,number)=>({
 name:names[number%names.length],avatar:number%4,
 key:createHash('sha256').update('vybe-telefono-finto-'+number).digest('hex'),
 async send(song,{key=this.key,...changes}={}){
  const response=await fetch(url+'/api/me/playback',{method:'PUT',
   headers:{'Content-Type':'application/json',Authorization:'Bearer '+key},
   body:JSON.stringify({name:this.name,avatar:this.avatar,adult:true,sharing:!!song,song,...changes}),
   signal:AbortSignal.timeout(2500)});
  return response.status;
 },
 async post(path,body){
  const response=await fetch(url+path,{method:'POST',
   headers:{'Content-Type':'application/json',Authorization:'Bearer '+this.key},
   body:JSON.stringify(body),signal:AbortSignal.timeout(2500)});
  return {status:response.status,data:response.status===200?await response.json():null};
 },
 nearby(place=null){return this.post('/api/me/nearby',{place})},
 write(person,text){return this.post(`/api/people/${person}/note`,{text})},
 act(person,action,body={}){return this.post(`/api/people/${person}/${action}`,body)}
});

const live=async url=>(await fetch(url+'/api/live',{signal:AbortSignal.timeout(2500)})).json();

async function check(){
 let server=await startServer('target/browser','0');
 const step=async(label,action)=>{await action();console.log('✔ '+label)};
 const titles=async()=>(await live(server.url)).map(s=>s.title);
 try{
  const [a,b,c]=[0,1,2].map(n=>phone(server.url,n));
  await step('elenco vuoto all’avvio',async()=>assert.deepEqual(await live(server.url),[]));
  await step('tre telefoni, dal più recente, senza nomi',async()=>{
   for(const [p,song] of [[a,songs[0]],[b,songs[1]],[c,songs[2]]])assert.equal(await p.send(song),204);
   assert.deepEqual(await live(server.url),[{...songs[2],avatar:2},{...songs[1],avatar:1},{...songs[0],avatar:0}]);
  });
  await step('l’invio ripetuto non sposta il brano',async()=>{
   assert.equal(await a.send(songs[0]),204);
   assert.deepEqual(await titles(),[songs[2].title,songs[1].title,songs[0].title]);
  });
  await step('il brano nuovo va in cima',async()=>{
   assert.equal(await a.send(songs[4]),204);
   assert.deepEqual(await titles(),[songs[4].title,songs[2].title,songs[1].title]);
  });
  await step('la pausa toglie il brano, la ripresa lo riporta in cima',async()=>{
   assert.equal(await b.send(null),204);
   assert.deepEqual(await titles(),[songs[4].title,songs[2].title]);
   assert.equal(await b.send(songs[1]),204);
   assert.equal((await titles())[0],songs[1].title);
  });
  await step('chi è vicino si vede, i più affini in cima',async()=>{
   await a.send({title:'Wait',artist:'M83'});
   await b.send(songs[4]);
   await c.send(songs[0]);
   await a.nearby(here);
   await b.nearby(north(20));
   await c.nearby(north(90));
   const {data}=await a.nearby(here);
   assert.deepEqual(data.people.map(p=>[p.title,p.match]),[[songs[0].title,'artist'],[songs[4].title,'recent']]);
   assert.equal(data.limited,false);
  });
  await step('chi si allontana sparisce solo dopo 15-45 secondi',async()=>{
   // Le celle sono fisse: fino a circa 280 metri dipende da dove cadono i confini.
   const start=Date.now();
   for(;;await wait(1000)){
    await b.nearby(north(300));
    const titles=(await a.nearby()).data.people.map(p=>p.title),seconds=(Date.now()-start)/1000;
    if(!titles.includes(songs[4].title)){
     assert.deepEqual(titles,[songs[0].title]);
     assert.ok(seconds>=15,`Sparito dopo ${seconds} s`);
     break;
    }
    assert.ok(seconds<47,'Ancora visibile');
   }
   // I brani scadono dopo 100 secondi.
   for(const [p,song] of [[a,{title:'Wait',artist:'M83'}],[b,songs[4]],[c,songs[0]]])assert.equal(await p.send(song),204);
  });
  await step('un salto impossibile non cambia la posizione',async()=>{
   await c.nearby({lat:41.9,lon:12.49});
   assert.deepEqual((await a.nearby()).data.people.map(p=>p.title),[songs[0].title]);
  });
  await step('ID opachi, inutili a chi non ha incontrato la persona',async()=>{
   const [{person}]=(await a.nearby()).data.people,[{person:other}]=(await c.nearby()).data.people;
   assert.match(person,/^[0-9a-f]{32}$/);
   assert.notEqual(person,other);
   for(const action of ['block','report'])
    assert.equal((await b.act(person,action,action==='report'?{reason:'spam'}:{})).status,404);
  });
  await step('una nota, la risposta apre la chat e mostra i nomi',async()=>{
   const [{person}]=(await a.nearby()).data.people;
   assert.equal((await a.write(person,'Ciao')).status,204);
   assert.equal((await a.write(person,'Ehi')).status,409);
   const [note]=(await c.nearby()).data.chats;
   assert.equal(note.name,null);
   assert.equal((await c.write(note.person,'Eccomi')).status,204);
   const [chat]=(await a.nearby()).data.chats;
   assert.equal(chat.name,c.name);
   assert.deepEqual(chat.messages.map(m=>m.text),['Ciao','Eccomi']);
  });
  await step('la segnalazione blocca, solo chi ha bloccato può sbloccare',async()=>{
   const [{person}]=(await a.nearby()).data.chats,[{person:other}]=(await c.nearby()).data.chats;
   assert.equal((await a.act(person,'report',{reason:'boh'})).status,400);
   assert.equal((await a.act(person,'report',{reason:'spam'})).status,204);
   const {data}=await a.nearby();
   assert.deepEqual([data.people,data.chats],[[],[]]);
   assert.deepEqual(data.blocked,[{person,avatar:c.avatar,name:c.name,song:songs[0]}]);
   assert.deepEqual((await c.nearby()).data.blocked,[]);
   assert.equal((await c.act(other,'unblock')).status,404);
   assert.equal((await a.act(person,'unblock')).status,204);
   const after=(await a.nearby()).data;
   assert.deepEqual([after.people.length,after.chats,after.blocked],[1,[],[]]);
  });
  await step('dati non validi rifiutati senza cambiare l’elenco',async()=>{
   const before=await live(server.url);
   assert.equal(await a.send(songs[3],{key:'finta'}),401);
   assert.equal(await a.send(songs[3],{avatar:9}),400);
   assert.equal(await a.send(songs[3],{adult:false}),400);
   assert.equal(await a.send({title:'',artist:'M83'}),400);
   assert.equal(await a.send({title:'x'.repeat(3000),artist:'M83'}),400);
   assert.deepEqual(await live(server.url),before);
  });
  await step('256 telefoni insieme, il successivo è rifiutato',async()=>{
   const crowd=await Promise.all(Array.from({length:253},(_,n)=>phone(server.url,n+3).send(songs[n%songs.length])));
   assert.ok(crowd.every(status=>status===204));
   assert.equal((await live(server.url)).length,256);
   assert.equal(await phone(server.url,256).send(songs[0]),503);
   assert.equal(await a.send(songs[0]),204);
  });
  await step('il riavvio del server cancella tutto',async()=>{
   await server.stop();
   server=await startServer('target/browser','0');
   assert.deepEqual(await live(server.url),[]);
  });
  console.log('Prova superata');
 }finally{
  await server.stop();
 }
}

async function demo(seconds){
 const port=process.env.VYBE_PORT||'4317';
 let url='http://127.0.0.1:'+port,server;
 // Usa il server già avviato, altrimenti ne avvia uno.
 if(!await live(url).then(Array.isArray,()=>false)){
  server=await startServer('target',port);
  url=server.url;
 }
 console.log(`Apri ${url}  |  ${names.length} telefoni finti  |  Ctrl+C per uscire`);
 const end=new AbortController();
 process.once('SIGINT',()=>end.abort());
 if(seconds)setTimeout(()=>end.abort(),seconds*1000).unref();
 const pick=list=>list[Math.floor(Math.random()*list.length)];
 const pause=ms=>wait(ms,undefined,{signal:end.signal});
 const phones=names.map((_,n)=>phone(url,n));
 const send=async(p,song)=>{
  const result=await p.send(song).catch(()=>'server non raggiungibile');
  if(!end.signal.aborted)console.log(`${p.name.padEnd(5)} ${song?`▶ ${song.title} – ${song.artist}`:'⏸ pausa'}${result===204?'':`  (errore: ${result})`}`);
 };
 // Tutti vicini tranne l'ultimo. Rispondono alle note e nelle chat.
 const replies=['Che bella scelta!','La ascolto da giorni','Consigliami qualcosa di simile','Dal vivo è ancora meglio'];
 const stay=async(p,n)=>{
  try{
   for(;;await pause(NEARBY)){
    const {data}=await p.nearby(north(n===names.length-1?300:n*15)).catch(()=>({}));
    for(const chat of data?.chats||[]){
     if(chat.messages.at(-1).mine)continue;
     await pause(2500);
     await p.write(chat.person,replies[chat.total%replies.length]).catch(()=>{});
    }
   }
  }catch(error){if(!end.signal.aborted)throw error}
 };
 await Promise.all(phones.flatMap((p,n)=>[stay(p,n),(async()=>{
  try{
   await pause(n*1500);
   for(let song;;){
    song=Math.random()<.2&&song?null:pick(songs.filter(s=>s!==song));
    await send(p,song);
    let left=song?15000+Math.random()*60000:8000;
    for(;song&&left>HEARTBEAT;left-=HEARTBEAT){await pause(HEARTBEAT);await p.send(song).catch(()=>{})}
    await pause(left);
   }
  }catch(error){if(!end.signal.aborted)throw error}
 })()]));
 // Non lasciare brani finti su un server che resta acceso.
 if(server)await server.stop();
 else await Promise.allSettled(phones.map(p=>p.send(null)));
 console.log('Simulazione terminata');
}

if(process.argv[1]===fileURLToPath(import.meta.url)){
 const option=process.argv[2];
 if(option==='--prova')await check();
 else if(option===undefined||Number(option)>0)await demo(Number(option));
 else{console.error('Uso: node tests/simula.mjs [secondi | --prova]');process.exitCode=1}
}

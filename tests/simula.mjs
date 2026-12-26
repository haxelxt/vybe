// Telefoni finti che parlano al server locale come l'app Android.
//   node tests/simula.mjs            demo continua, da guardare nel browser (Ctrl+C per uscire)
//   node tests/simula.mjs 60         la stessa demo, per 60 secondi
//   node tests/simula.mjs --prova    prova automatica su un server isolato
import {createHash,randomBytes} from 'node:crypto';
import assert from 'node:assert/strict';
import {fileURLToPath} from 'node:url';
import {setTimeout as wait} from 'node:timers/promises';
import {build,command,isolated,start} from './server.mjs';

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

// Una credenziale stabile per telefono, chiaramente finta.
export const phone=(url,number)=>({
 move(next){url=next},
 name:names[number%names.length],avatar:number%4,
 key:createHash('sha256').update('vybe-telefono-finto-'+number).digest('hex'),
 async call(method,path,body,key=this.key){
  const response=await fetch(url+path,{method,
   headers:{'Content-Type':'application/json',Authorization:'Bearer '+key,'Vybe-Partial':'1'},
   body:body&&JSON.stringify(body),signal:AbortSignal.timeout(2500)});
  return {status:response.status,data:response.status===200?await response.json():null};
 },
 // Come l'app: aggiorna il profilo e lo registra solo se il server non lo conosce.
 async send(song,{key=this.key,...changes}={}){
  const profile={name:this.name,avatar:this.avatar,adult:true};
  const put=()=>this.call('PUT','/api/me/playback',{...profile,sharing:!!song,song,...changes},key);
  const {status}=await put();
  if(status!==404)return status;
  const joined=await this.call('POST','/api/me',profile,key);
  return joined.status===204?(await put()).status:joined.status;
 },
 post(path,body){return this.call('POST',path,body)},
 leave(){return this.call('DELETE','/api/me')},
 // Come l'app: riceve solo le chat cambiate e le unisce a quelle che ha, e tiene blocchi e
 // conversazioni chiuse quando sono null. Con lost la risposta non arriva mai, e il telefono
 // resta com'era.
 chats:[],blocked:[],closed:[],version:null,
 async nearby(place=null,{lost}={}){
  const reply=await this.post('/api/me/nearby',{place,since:this.version}),{data}=reply;
  if(!data||lost)return reply;
  this.received=data.chats.length;
  if(data.order){
   const all=new Map([...this.chats,...data.chats].map(chat=>[chat.person,chat]));
   this.chats=data.order.map(person=>all.get(person));
   assert.ok(this.chats.every(Boolean),'Manca una chat mai ricevuta');
  }
  this.blocked=data.blocked??this.blocked;
  this.closed=data.closed??this.closed;
  this.version=data.version;
  return {...reply,data:{...data,chats:this.chats,blocked:this.blocked,closed:this.closed}};
 },
 write(person,text,once=code()){return this.post(`/api/people/${person}/note`,{text,code:once})},
 act(person,action,body={}){return this.post(`/api/people/${person}/${action}`,body)}
});

// Una sola volta per ogni messaggio: chi lo ripete usa lo stesso.
export const code=()=>randomBytes(16).toString('hex');

const live=async url=>(await fetch(url+'/api/live',{signal:AbortSignal.timeout(2500)})).json();

async function check(){
 const dir='target/browser';
 build(dir);
 const {env,drop}=await isolated(dir);
 env.VYBE_MAX_PROFILES='300';
 let server;
 const step=async(label,action)=>{await action();console.log('✔ '+label)};
 const titles=async()=>(await live(server.url)).map(s=>s.title);
 try{
  server=await start(dir,'0',env);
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
  await step('una risposta persa non fa perdere messaggi',async()=>{
   const [{person}]=(await a.nearby()).data.chats;
   assert.equal((await c.write(c.chats[0].person,'Perso')).status,204);
   await a.nearby(null,{lost:true});
   assert.equal((await a.nearby()).data.chats[0].messages.at(-1).text,'Perso');
   assert.equal(a.received,1);
   // Ricevuto: non viaggia più.
   assert.equal((await a.nearby()).data.chats[0].person,person);
   assert.equal(a.received,0);
  });
  await step('un messaggio ripetuto con lo stesso codice arriva una volta',async()=>{
   const [{person}]=a.chats,same=code();
   for(let n=0;n<3;n++)assert.equal((await a.write(person,'Una volta',same)).status,204);
   assert.equal((await a.write(person,'Una volta')).status,204);
   const texts=(await c.nearby()).data.chats[0].messages.map(m=>m.text);
   assert.deepEqual(texts,['Ciao','Eccomi','Perso','Una volta','Una volta']);
  });
  await step('la segnalazione blocca, solo chi ha bloccato può sbloccare',async()=>{
   const [{person}]=(await a.nearby()).data.chats,[{person:other}]=(await c.nearby()).data.chats;
   assert.equal((await a.act(person,'report',{reason:'boh'})).status,400);
   assert.equal((await a.act(person,'report',{reason:'spam'})).status,204);
   const {data}=await a.nearby();
   assert.deepEqual([data.people,data.chats],[[],[]]);
   assert.deepEqual(data.blocked,[{person,avatar:c.avatar,name:c.name,song:songs[0]}]);
   const theirs=(await c.nearby()).data;
   assert.deepEqual(theirs.blocked,[]);
   // Chi è stato segnalato può a sua volta segnalare, chi l'ha già fatto non lo rivede.
   assert.deepEqual([data.closed,theirs.closed],[[],[{person:other,avatar:a.avatar,name:a.name}]]);
   assert.equal((await c.act(other,'unblock')).status,404);
   assert.equal((await a.act(person,'unblock')).status,204);
   const after=(await a.nearby()).data;
   assert.deepEqual([after.people.length,after.chats,after.blocked],[1,[],[]]);
  });
  await step('esclusione e riammissione con il server acceso',async()=>{
   const run=(...args)=>command(dir,env,...args);
   // Nel terminale del server solo il numero, nell'elenco niente messaggi, nel dettaglio tutto.
   const seen=server.lines.join('\n');
   assert.match(seen,/SEGNALAZIONE 1 ricevuta/);
   assert.doesNotMatch(seen,/spam|Nova|Perso|Eccomi/);
   assert.match(run('segnalazioni'),/^1  \|.*spam.*"Nova"[^]*aperte: 1/);
   assert.doesNotMatch(run('segnalazioni'),/Perso/);
   const detail=run('segnalazioni','mostra',1);
   assert.match(detail,/Ultimo messaggio: "Perso"/);
   // La conversazione intera, con chi ha scritto ogni messaggio.
   assert.match(detail,/\(segnala\): "Ciao"\n.*\(segnalata\): "Eccomi"\n.*\(segnalata\): "Perso"\n(.*\(segnala\): "Una volta"\n){2}/);
   const id=detail.match(/Persona segnalata: (\d+)/)[1];
   assert.equal((await a.nearby()).data.people.length,1);
   assert.match(run('escludi',id),/esclusa/);
   assert.deepEqual((await a.nearby()).data.people,[]);
   const start=Date.now();
   while((await titles()).includes(songs[0].title)){
    assert.ok(Date.now()-start<5000,'Ancora nella pagina');
    await wait(200);
   }
   assert.equal(await c.send(songs[0]),403);
   assert.equal((await c.nearby(here)).status,403);
   assert.match(run('esclusi'),new RegExp(`persona ${id}\\n`));
   assert.match(run('riammetti',id),/riammessa/);
   assert.equal(await c.send(songs[0]),204);
   await c.nearby(north(90));
   assert.equal((await a.nearby()).data.people.length,1);
   assert.match(detail,/stessa persona: nessuna/);
   const [{person:again}]=(await a.nearby()).data.people;
   assert.equal((await a.act(again,'report',{reason:'minor'})).status,204);
   assert.equal((await a.act(again,'unblock')).status,204);
   assert.match(run('segnalazioni','mostra',2),/stessa persona:\n1  \|.*spam.*aperta  \|  "Perso"/);
   assert.match(run('segnalazioni','chiudi',1),/1 chiusa.*\n.*restano aperte: 2 \(sembra minorenne\)/);
   assert.match(run('segnalazioni'),/aperte: 1/);
   assert.doesNotMatch(run('segnalazioni','chiudi',2),/restano/);
   assert.match(run('segnalazioni'),/aperte: 0/);
   assert.throws(()=>run('escludi',999999),/Nessuna persona/);
   // Un altro si esclude, si cancella e torna con la stessa credenziale.
   const d=phone(server.url,900);
   assert.equal(await d.send(songs[5]),204);
   const last=Number(id)+1;
   assert.match(run('escludi',last),/esclusa/);
   assert.equal((await d.leave()).status,204);
   assert.equal(await d.send(songs[5]),403);
   assert.match(run('esclusi'),/senza profilo/);
   run('riammetti',last);
   assert.match(run('esclusi'),/escluse: 0/);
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
  await step('dopo un riavvio restano profili, chat e blocchi, ma nessun brano',async()=>{
   const [{person}]=(await a.nearby()).data.people;
   assert.equal((await a.write(person,'Di nuovo')).status,204);
   assert.equal((await c.write((await c.nearby()).data.chats[0].person,'Sono qui')).status,204);
   await b.send(songs[1]);
   // Era lontano: l'arrivo si vede dopo 15-45 secondi.
   let other;
   for(const end=Date.now()+47000;!other&&Date.now()<end;await wait(1000))[other]=(await b.nearby(here)).data.people;
   assert.equal((await b.act(other.person,'block')).status,204);
   const before=[(await a.nearby()).data.chats,(await b.nearby()).data.blocked];
   assert.deepEqual([before[0][0].messages.length,before[1].length],[2,1]);
   await server.stop();
   server=await start(dir,'0',env);
   [a,b,c].forEach(p=>p.move(server.url));
   assert.deepEqual(await live(server.url),[]);
   const after=(await a.nearby()).data;
   assert.deepEqual([after.visible,after.people],[false,[]]);
   assert.deepEqual([after.chats,(await b.nearby()).data.blocked],before);
   // La versione di prima del riavvio non vale più: arriva tutto.
   assert.equal(a.received,1);
   assert.equal(await a.send(songs[0]),204);
  });
  await step('il profilo cancellato sparisce e un invio in ritardo non lo ricrea',async()=>{
   assert.equal(await c.send(songs[2]),204);
   assert.equal((await c.leave()).status,204);
   assert.deepEqual(await titles(),[songs[0].title]);
   const {data}=await a.nearby();
   assert.deepEqual(data.chats,[]);
   // La conversazione si può ancora segnalare, senza nessuno da bloccare.
   const [gone]=data.closed;
   assert.deepEqual([data.closed.length,gone.avatar,gone.name],[1,c.avatar,c.name]);
   assert.equal((await a.act(gone.person,'block')).status,404);
   assert.equal((await a.act(gone.person,'report',{reason:'harassment'})).status,204);
   const after=(await a.nearby()).data;
   assert.deepEqual([after.closed,after.blocked],[[],[]]);
   assert.match(command(dir,env,'segnalazioni','mostra',3),/molestie[^]*"Nova"[^]*"Di nuovo"\n.*\(segnalata\): "Sono qui"/);
   const late={name:c.name,avatar:c.avatar,adult:true,sharing:true,song:songs[2]};
   assert.equal((await c.call('PUT','/api/me/playback',late)).status,404);
   assert.equal((await c.nearby(here)).status,404);
   assert.equal((await c.leave()).status,404);
   assert.deepEqual(await titles(),[songs[0].title]);
  });
  await step('oltre 256 telefoni insieme, poi il limite configurato',async()=>{
   // A gruppi: sono tutte iscrizioni nuove e avvengono una alla volta.
   for(let n=3;n<301;n+=20){
    const group=Array.from({length:Math.min(20,301-n)},(_,k)=>phone(server.url,n+k).send(songs[k%songs.length]));
    assert.ok((await Promise.all(group)).every(status=>status===204));
   }
   assert.equal(await phone(server.url,301).send(songs[0]),503);
   assert.equal((await live(server.url)).length,299);
   assert.equal(await a.send(songs[1]),204);
   assert.equal(await phone(server.url,300).send(songs[1]),204);
  });
  await step('senza VYBE_DEMO niente pagina né elenco, il resto funziona',async()=>{
   await server.stop();
   server=await start(dir,'0',{...env,VYBE_DEMO:''});
   a.move(server.url);
   for(const path of ['/','/app.js','/api/live'])assert.equal((await fetch(server.url+path)).status,404);
   assert.equal(await a.send(songs[1]),204);
  });
  console.log('Prova superata');
 }finally{
  await server?.stop();
  drop();
 }
}

async function demo(seconds){
 const port=process.env.VYBE_PORT||'4317';
 let url='http://127.0.0.1:'+port,server;
 // Usa il server già avviato, altrimenti ne avvia uno.
 const page=await fetch(url+'/api/live',{signal:AbortSignal.timeout(2500)}).then(r=>r.status,()=>0);
 if(page===404)throw Error('Il server acceso non mostra la pagina: riavvialo con VYBE_DEMO=1');
 if(page!==200){
  build('target');
  server=await start('target',port);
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
 // Non lasciare profili finti nel database.
 await Promise.allSettled(phones.map(p=>p.leave()));
 await server?.stop();
 console.log('Simulazione terminata');
}

if(process.argv[1]===fileURLToPath(import.meta.url)){
 const option=process.argv[2];
 if(option==='--prova')await check();
 else if(option===undefined||Number(option)>0)await demo(Number(option));
 else{console.error('Uso: node tests/simula.mjs [secondi | --prova]');process.exitCode=1}
}

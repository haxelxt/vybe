// Prova di carico: 1000 telefoni sul server locale, con lo stesso ritmo dell'app.
//   node tests/carico.mjs               1000 telefoni per 60 secondi
//   node tests/carico.mjs 200 30        200 telefoni per 30 secondi
//   node tests/carico.mjs 200 30 50     in gruppi da 50 che si vedono tra loro, invece che da 20
//   node tests/carico.mjs 200 30 tutti  tutti nello stesso posto
// Compila il server ottimizzato e usa un database proprio, eliminato alla fine.
// Telefoni, server e database stanno sullo stesso computer: i tempi non comprendono la rete.
import {createHash} from 'node:crypto';
import http from 'node:http';
import os from 'node:os';
import {setTimeout as wait} from 'node:timers/promises';
import {build,isolated,start} from './server.mjs';
import {code} from './simula.mjs';

const count=Number(process.argv[2]||1000),seconds=Number(process.argv[3]||60);
// Quanti telefoni si vedono tra loro.
const group=process.argv[4]==='tutti'?count:Number(process.argv[4]||20);
if(!(count>0&&seconds>0&&group>0)){
 console.error('Uso: node tests/carico.mjs [telefoni] [secondi] [gruppo | tutti]');
 process.exit(1);
}
const NEARBY=3000,HEARTBEAT=45000,SONG=180000,WRITE=30000; // Un messaggio ogni 30 secondi a telefono.
const TIMEOUT=2500; // Come in Net.java.
const SHOWN=60; // Il server non mostra più persone di così.
const dir='target/browser';
build(dir);
build(dir,'--release');
const {env,drop}=await isolated(dir);
const server=await start(dir,'0',env,'release');
// Una connessione aperta per telefono: aprirne una a richiesta esaurirebbe le porte di questo
// computer, che qui fa da tutti i telefoni insieme.
const agent=new http.Agent({keepAlive:true});
let samples=new Map(),bytes=0;

function call(key,label,method,path,body){
 const begin=performance.now();
 const request=new Promise((resolve,reject)=>{
  const text=JSON.stringify(body);
  const req=http.request(server.url+path,{method,agent,signal:AbortSignal.timeout(TIMEOUT),
   headers:{'Content-Type':'application/json','Content-Length':Buffer.byteLength(text),Authorization:'Bearer '+key}},
   res=>{
    const parts=[];
    res.on('data',part=>parts.push(part)).on('error',reject).on('end',()=>{
     const data=Buffer.concat(parts);
     bytes+=data.length;
     resolve({status:res.statusCode,data:res.statusCode===200?JSON.parse(data):null});
    });
   });
  req.on('error',reject);
  req.end(text);
 });
 return request.catch(error=>({status:error.name==='AbortError'||error.name==='TimeoutError'?'timeout':error.code||error.message,data:null}))
  .then(reply=>{
   const own=samples.get(label)||samples.set(label,{times:[],errors:{}}).get(label);
   own.times.push(performance.now()-begin);
   if(reply.status!==200&&reply.status!==204)own.errors[reply.status]=(own.errors[reply.status]||0)+1;
   return reply;
  });
}

class Phone{
 constructor(n){
  this.n=n;
  this.key=createHash('sha256').update('vybe-carico-'+n).digest('hex');
  // Un gruppo ogni 1000 metri: chi sta in gruppi diversi non si vede.
  this.place={lat:45+Math.floor(n/group)*1000/111195,lon:9.19};
  this.profile={name:'Telefono '+n,avatar:n%4,adult:true};
  this.chats=new Map();
  this.version=null;
  this.people=[];
 }
 join(){return call(this.key,'iscrizione','POST','/api/me',this.profile)}
 play(){
  const song={title:'Brano '+Math.floor((Date.now()+this.n*1000)/SONG),artist:'Artista '+this.n%7};
  return call(this.key,'brano','PUT','/api/me/playback',{...this.profile,sharing:true,song});
 }
 async look(){
  const {data}=await call(this.key,'aggiornamento','POST','/api/me/nearby',{place:this.place,since:this.version});
  if(!data)return;
  for(const chat of data.chats)this.chats.set(chat.person,chat);
  if(data.order)this.chats=new Map(data.order.map(id=>[id,this.chats.get(id)]));
  this.version=data.version;
  this.people=data.people;
 }
 // Risponde a chi aspetta, continua una chat, altrimenti scrive a qualcuno di nuovo.
 async write(){
  const chats=[...this.chats.values()],pick=list=>list[Math.floor(Math.random()*list.length)];
  const to=chats.find(c=>!c.messages.at(-1).mine)||pick(chats.filter(c=>c.name))
   ||pick(this.people.filter(p=>!this.chats.has(p.person)));
  if(to)await call(this.key,'messaggio','POST',`/api/people/${to.person}/note`,{text:'Messaggio di prova da '+this.n,code:code()});
 }
}

// Ogni telefono parte in un momento diverso e aspetta la risposta prima di ricominciare.
async function every(pause,end,action){
 for(await wait(Math.min(Math.random()*pause,end-Date.now()));Date.now()<end;){
  const begin=Date.now();
  await action();
  await wait(Math.max(0,Math.min(begin+pause,end)-Date.now()));
 }
}

const pad=(value,size)=>String(value).padStart(size);
function report(title,elapsed){
 console.log(`\n${title}`);
 console.log('richiesta        numero  mediana    95%    99%   massimo  errori');
 let total=0,failed=0;
 const all={times:[...samples.values()].flatMap(own=>own.times),errors:{}};
 for(const {errors} of samples.values())for(const [kind,n] of Object.entries(errors))all.errors[kind]=(all.errors[kind]||0)+n;
 for(const [label,{times,errors}] of [...samples,['tutte',all]]){
  times.sort((a,b)=>a-b);
  const at=share=>times[Math.min(times.length-1,Math.floor(times.length*share))].toFixed(0);
  const wrong=Object.values(errors).reduce((a,b)=>a+b,0);
  if(label==='tutte')[total,failed]=[times.length,wrong];
  console.log(`${label.padEnd(15)}${pad(times.length,8)}${pad(at(.5),6)} ms${pad(at(.95),5)} ms${pad(at(.99),4)} ms${pad(at(1),7)} ms${pad(wrong,8)}  ${wrong?JSON.stringify(errors):''}`);
 }
 console.log(`${total} richieste, ${(total/elapsed).toFixed(0)} al secondo, ${(bytes/elapsed/1024).toFixed(0)} KB/s inviati dal server, ${failed} errori`);
 return failed;
}

let failed=0;
try{
 console.log(`${count} telefoni in gruppi da ${group}, ${seconds} secondi  |  ${os.cpus()[0].model.trim()}, ${os.cpus().length} thread, ${Math.round(os.totalmem()/2**30)} GB`);
 const phones=Array.from({length:count},(_,n)=>new Phone(n));
 let begin=Date.now();
 for(let n=0;n<count;n+=20)await Promise.all(phones.slice(n,n+20).map(async p=>{await p.join();await p.play();await p.look()}));
 failed+=report('Ingresso, 20 telefoni alla volta',(Date.now()-begin)/1000);
 samples=new Map();bytes=0;
 begin=Date.now();
 const end=begin+seconds*1000;
 await Promise.all(phones.flatMap(p=>[every(NEARBY,end,()=>p.look()),every(HEARTBEAT,end,()=>p.play()),every(WRITE,end,()=>p.write())]));
 failed+=report('A regime',(Date.now()-begin)/1000);
 const others=p=>Math.min(group,count-Math.floor(p.n/group)*group)-1; // L'ultimo gruppo può essere più piccolo.
 const visible=phones.filter(p=>p.people.length>=Math.min(others(p),SHOWN)).length;
 console.log(`${visible} telefoni su ${count} vedono il proprio gruppo, ${phones.filter(p=>p.chats.size).length} hanno almeno una chat`);
}finally{
 agent.destroy();
 await server.stop();
 drop();
}
if(failed)process.exitCode=1;

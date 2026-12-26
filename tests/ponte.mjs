// Un ponte tra il telefono e il server, che annota le richieste e le ostacola a comando.
// Sta in un thread a parte: chi prova l'app si ferma ad aspettare adb, il ponte non deve.
import http from 'node:http';
import {once} from 'node:events';
import {setTimeout as wait} from 'node:timers/promises';
import {Worker,isMainThread,parentPort,workerData} from 'node:worker_threads';

// target: indirizzo del server. slow: millisecondi di attesa prima di rispondere a nearby.
// late: millisecondi tra l'arrivo di un messaggio al server e la sua conferma al telefono.
// down: rifiuta tutto. lose: la prima richiesta che finisce così arriva al server, ma la
// risposta si perde.
export async function bridge(target){
 const worker=new Worker(new URL(import.meta.url),{workerData:{target,slow:0,late:0,down:false,lose:null}});
 const seen=[];
 const [port]=await once(worker,'message');
 worker.on('message',({id,...entry})=>{seen[id]=Object.assign(seen[id]||{},entry)});
 return {
  url:'http://127.0.0.1:'+port,
  // In ordine di arrivo. polling: quante richieste nearby erano ancora senza risposta.
  seen,
  set:change=>worker.postMessage(change),
  stop:()=>worker.terminate()
 };
}

function serve(rules){
 let count=0,polling=0;
 const server=http.createServer(async(req,res)=>{
  const id=count++,start=Date.now(),nearby=req.url.endsWith('/nearby'),parts=[];
  parentPort.postMessage({id,at:start,path:req.url,polling,body:''});
  if(rules.down){req.socket.destroy();return}
  if(nearby)polling++;
  try{
   for await(const part of req)parts.push(part);
   const body=Buffer.concat(parts);
   parentPort.postMessage({id,body:body.toString()});
   if(nearby&&rules.slow)await wait(rules.slow);
   const url=new URL(req.url,rules.target),headers={...req.headers};
   delete headers['transfer-encoding'];
   const reply=await new Promise((resolve,reject)=>http.request(url,
    {method:req.method,headers:{...headers,host:url.host,'content-length':body.length,connection:'close'}},resolve)
    .on('error',reject).end(body));
   const answer=[];
   for await(const part of reply)answer.push(part);
   if(rules.late&&req.url.endsWith('/note'))await wait(rules.late);
   const lost=!!rules.lose&&req.url.endsWith(rules.lose);
   parentPort.postMessage({id,status:reply.statusCode,ms:Date.now()-start,lost});
   if(lost){rules.lose=null;return}
   res.writeHead(reply.statusCode,{'content-type':reply.headers['content-type']||'text/plain',connection:'close'});
   res.end(Buffer.concat(answer));
  }catch(error){
   parentPort.postMessage({id,error:error.message});
   req.socket.destroy();
  }finally{if(nearby)polling--}
 });
 parentPort.on('message',change=>Object.assign(rules,change));
 server.listen(0,'127.0.0.1',()=>parentPort.postMessage(server.address().port));
}

if(!isMainThread&&workerData?.target)serve(workerData);

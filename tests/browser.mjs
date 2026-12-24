// Prova la pagina in Chrome con un server isolato e telefoni simulati via HTTP.
import {spawn,execFileSync} from 'node:child_process';
import fs from 'node:fs';
import {once} from 'node:events';
import {createInterface} from 'node:readline';
import assert from 'node:assert/strict';
import {setTimeout as wait} from 'node:timers/promises';

const windows=process.platform==='win32';
const chrome=process.env.CHROME_PATH||(windows?'C:/Program Files/Google/Chrome/Application/chrome.exe':'google-chrome');
const dir='target/browser';
execFileSync('cargo',['build','--locked','--target-dir',dir],{stdio:'inherit'});
const profile=fs.mkdtempSync(dir+'/profilo-');
const p=spawn(chrome,['--remote-debugging-pipe','--headless=new','--disable-background-networking','--no-first-run',
 '--disable-sync','--no-default-browser-check','--user-data-dir='+fs.realpathSync(profile)],
 {stdio:['ignore','ignore','inherit','pipe','pipe'],windowsHide:true});
const requests=new Map(),errors=[];
p.once('exit',()=>{
 for(const finish of requests.values())finish({error:{message:'Chrome terminato'}});
 requests.clear();
});
let id=0,data='';
p.stdio[4].setEncoding('utf8').on('data',chunk=>{
 data+=chunk;
 for(let i;(i=data.indexOf('\0'))>=0;){
  const event=JSON.parse(data.slice(0,i));data=data.slice(i+1);
  if(event.id){requests.get(event.id)?.(event);requests.delete(event.id)}
  if(event.method==='Runtime.exceptionThrown')errors.push(event.params.exceptionDetails);
 }
});
const send=(method,params={},sessionId)=>new Promise((resolve,reject)=>{
 requests.set(++id,msg=>msg.error?reject(Error(msg.error.message)):resolve(msg.result));
 p.stdio[3].write(JSON.stringify({method,id,params,sessionId})+'\0');
});

async function scenario(width,height){
 const server=spawn(dir+'/debug/vybe'+(windows?'.exe':''),[],
  {env:{...process.env,VYBE_PORT:'0'},windowsHide:true,stdio:['ignore','pipe','inherit']});
 const stopped=once(server,'exit');
 try{
  const [line]=await Promise.race([once(createInterface({input:server.stdout}),'line'),stopped]);
  const url=line.match(/http:\/\/127\.0\.0\.1:\d+/)[0];
  const phone=async(key,name,avatar,song)=>{
   const response=await fetch(url+'/api/me/playback',{method:'PUT',
    headers:{'Content-Type':'application/json',Authorization:'Bearer '+key.repeat(64)},
    body:JSON.stringify({name,avatar,adult:true,sharing:!!song,song})});
   assert.equal(response.status,204);
  };
  const {targetId}=await send('Target.createTarget',{url:'about:blank'});
  const {sessionId:s}=await send('Target.attachToTarget',{targetId,flatten:true});
  await send('Runtime.enable',{},s);
  await send('Emulation.setDeviceMetricsOverride',{width,height,mobile:true,deviceScaleFactor:1},s);
  await send('Page.navigate',{url},s);
  const run=async expression=>{
   const {result,exceptionDetails}=await send('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true},s);
   if(exceptionDetails)throw Error(exceptionDetails.exception.description);
   return result.value;
  };
  const until=async expression=>{
   for(let n=0;n<200;n++){
    if(await run(expression))return;
    await wait(50);
   }
   assert.fail('Condizione non soddisfatta: '+expression);
  };
  const fits=async()=>{
   await run('document.fonts.ready.then(()=>true)');
   assert.deepEqual(await run(`[...document.querySelectorAll('body,button,article,article div,h1,#empty')].filter(e=>e.clientWidth&&(e.scrollWidth>e.clientWidth+1||e.getBoundingClientRect().right>innerWidth+1)).map(e=>e.outerHTML.slice(0,100))`),[]);
  };
  const shot=async name=>{
   if(width!==390)return;
   const {data}=await send('Page.captureScreenshot',{format:'png'},s);
   fs.writeFileSync(dir+'/'+name+'.png',Buffer.from(data,'base64'));
  };

  await until("document.readyState==='complete'&&!!document.querySelector('#empty:not([hidden])')");
  assert.ok(await run("document.fonts.load('16px Bricolage').then(f=>f.length===1)"));
  await fits();
  await phone('a','Ada',0,{title:'Midnight City',artist:'M83'});
  await phone('b','Leo',3,{title:'<img src=x onerror=alert(1)>',artist:'X'.repeat(128)});
  await until("document.querySelectorAll('article').length===2");
  assert.equal(await run("document.querySelector('article strong').textContent"),'<img src=x onerror=alert(1)>');
  assert.equal(await run("document.querySelectorAll('article img').length"),2);
  assert.ok(await run("!/Ada|Leo/.test(document.documentElement.outerHTML)"));
  await phone('b','Leo',3,{title:'Intro',artist:'The xx'});
  await until("document.querySelector('article strong').textContent==='Intro'");
  for(const lang of ['en','it']){
   if(await run('lang')!==lang)await run("$('#language').click()");
   assert.equal(await run('document.documentElement.lang'),lang);
   assert.equal(await run("$('article svg').getAttribute('aria-label')"),lang==='it'?'Gatto':'Cat');
   await fits();
   await shot('ascolti-'+lang);
  }
  await phone('b','Leo',3,null);
  await until("document.querySelectorAll('article').length===1");
  await phone('a','Ada',0,null);
  await until("!$('#empty').hidden");
  await shot('vuoto-it');
  server.kill();
  await stopped;
  await until("$('#status').textContent===messages.it.network&&$('#empty').hidden");
  assert.deepEqual(errors,[]);
  await send('Target.closeTarget',{targetId});
  console.log(width+' × '+height+' superato');
 }finally{
  if(server.exitCode===null&&!server.signalCode)server.kill();
  await stopped;
 }
}

const timeout=setTimeout(()=>p.kill(),120000);
try{
 for(const [w,h] of [[320,568],[390,844],[430,932]])await scenario(w,h);
}finally{
 clearTimeout(timeout);
 if(p.exitCode===null&&!p.signalCode&&!p.killed){
  const closed=once(p,'exit');
  await send('Browser.close');
  await closed;
 }
 fs.rmSync(profile,{recursive:true,force:true,maxRetries:5});
}

import {spawn,execFileSync} from 'node:child_process';
import fs from 'node:fs';
import {once} from 'node:events';
import {createInterface} from 'node:readline';
import assert from 'node:assert/strict';
import {setTimeout as wait} from 'node:timers/promises';

const chrome=process.env.CHROME_PATH || (process.platform==='win32'
 ? 'C:/Program Files/Google/Chrome/Application/chrome.exe' : 'google-chrome');
const dir='target/browser';
execFileSync('cargo',['build','--locked','--target-dir',dir],{stdio:'inherit'});
const exe=dir+'/debug/vybe'+(process.platform==='win32'?'.exe':'');
const profile=fs.mkdtempSync(dir+'/profilo-');
const p=spawn(chrome,['--remote-debugging-pipe','--headless=new','--disable-background-networking',
 '--no-first-run','--disable-sync','--no-default-browser-check','--user-data-dir='+fs.realpathSync(profile)],
 {stdio:['ignore','ignore','inherit','pipe','pipe'],windowsHide:true});
const requests=new Map();
p.once('exit',()=>{
 for(const finish of requests.values())finish({error:{message:'Chrome terminato'}});
 requests.clear();
});
let id=0,data='';
p.stdio[4].setEncoding('utf8').on('data',d=>{
 data+=d;
 for(let i;(i=data.indexOf('\0'))>=0;){
  const event=JSON.parse(data.slice(0,i));data=data.slice(i+1);
  if(event.id){
   requests.get(event.id)(event);
   requests.delete(event.id);
  }
  if(event.method==='Runtime.exceptionThrown')throw Error(event.params.exceptionDetails.text);
 }
});
function send(method,params={},sessionId){
 return new Promise((resolve,reject)=>{
  requests.set(++id,msg=>msg.error?reject(Error(msg.error.message)):resolve(msg.result));
  p.stdio[3].write(JSON.stringify({method,id,params,sessionId})+'\0');
 });
}
async function tab(url,i,width,height){
 const {targetId}=await send('Target.createTarget',{url:'about:blank'});
 const {sessionId:s}=await send('Target.attachToTarget',{targetId,flatten:true});
 await send('Runtime.enable',{},s);
 await send('Emulation.setDeviceMetricsOverride',{width,height,mobile:true,deviceScaleFactor:1},s);
 await send('Emulation.setTouchEmulationEnabled',{enabled:true},s);
 await send('Page.navigate',{url:url+'/?user='+i},s);
 const run=async expression=>{
  const {result,exceptionDetails}=await send('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true},s);
  if(exceptionDetails)throw Error(exceptionDetails.exception.description);
  return result.value;
 };
 run.session=s;
 run.tap=async selector=>{
  const point=await run(`(()=>{
   const el=document.querySelector('${selector}');
   el.scrollIntoView({block:'center'});
   const r=el.getBoundingClientRect();
   return {x:r.x+r.width/2,y:r.y+r.height/2};
  })()`);
  await send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[point]},s);
  await send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]},s);
 };
 run.focus=()=>send('Page.bringToFront',{},s);
 run.close=()=>send('Target.closeTarget',{targetId});
 run.until=async expression=>{
  for(let n=0;n<120;n++){
   if(await run(expression))return;
   await wait(50);
  }
  assert.fail('Condizione non soddisfatta: '+expression);
 };
 await run.until("!!document.querySelector('#list article')");
 assert.equal(await run('document.documentElement.scrollWidth'),width);
 return run;
}

async function scenario(width,height){
 const server=spawn(exe,[],{env:{...process.env,VYBE_PORT:'0'},windowsHide:true,stdio:['ignore','pipe','inherit']});
 const stopped=once(server,'exit');
 try{
  const lines=createInterface({input:server.stdout});
  const [line]=await Promise.race([once(lines,'line'),stopped]);
  const url=line.match(/http:\/\/127\.0\.0\.1:\d+/)[0];
  const a=await tab(url,0,width,height);
  const b=await tab(url,1,width,height);
  await a.focus();
  assert.equal(await a("document.querySelectorAll('article').length"),5);
  await a("window.scrollTo(0,document.documentElement.scrollHeight)");
  await a.until("$('#list article:last-child').getBoundingClientRect().bottom<=$('.player').getBoundingClientRect().top");
  await a("$('#openRadar').focus()");
  for(const type of ['keyDown','keyUp']){
   await send('Input.dispatchKeyEvent',{type,text:type==='keyDown'?'\r':'',key:'Enter',code:'Enter',windowsVirtualKeyCode:13},a.session);
  }
  await a.until("$('#map').open");
  await a.tap('.dot');
  await a.until("$('#detail').open");
  assert.ok(await a("$('#detail').open"));
  await a("$('#detail').close()");
  for(const count of [1,0,1]){
   await a.focus();
   await a("$('#row1 .heart').click()");
   await a.until("$('#row1 .heart').getAttribute('aria-pressed')==='"+Boolean(count)+"'");
   await b.focus();
   await b.until("$('#received').innerText.trim()==='"+count+"'");
   if(count)assert.match(await b("$('#likes').textContent"),/Alex/);
  }
  await b("$('#edit').click();$('#share').elements.title.value='T'.repeat(64);$('#share').requestSubmit()");
  await b.until("$('#received').innerText.trim()==='0' && !$('#music').open");
  await a.focus();
  await a.until("$('#row1 strong').textContent==='T'.repeat(64)");
  assert.equal(await a('document.documentElement.scrollWidth'),width);
  await a("$('#settings').click();$('#movement').elements.x.value=1500;$('#movement').requestSubmit()");
  await a.until("!!$('.empty')");
  await a("$('#settings').click();$('#reset').click()");
  await a.until("!!$('#row1')");
  await a("$('#visible').click()");
  await a.until("!view.active && !!$('.empty')");
  await a("$('#visible').click()");
  await a.until("view.active");
  await a("document.querySelector('[data-radius=\"20\"]').click()");
  await a.until("document.querySelectorAll('article').length===2");
  await a(`
   window.original=window.fetch;
   window.fetch=async (...args)=>{
    const r=await original(...args);
    const v=await r.json();
    v.song.title='Lenta';
    await new Promise(done=>setTimeout(done,1700));
    return Response.json(v);
   }
  `);
  await a.until("$('#current strong').textContent==='Lenta'");
  await a("window.fetch=original");
  await a.until("$('#current strong').textContent==='Midnight City'");
  server.kill();
  await stopped;
  await a.until("$('#subtitle').textContent.includes('non raggiungibile')");
  await a.close();
  await b.close();
  console.log(width+' × '+height+' superato');
 }finally{
  if(!server.killed)server.kill();
  await stopped;
 }
}

const timeout=setTimeout(()=>p.kill(),120000);
try{
 for(let pass=1;pass<=2;pass++){
  console.log('Esecuzione '+pass);
  for(const [w,h] of [[320,568],[390,844],[430,932]])await scenario(w,h);
 }
}finally{
 clearTimeout(timeout);
 if(p.exitCode===null && !p.signalCode && !p.killed){
  const closed=once(p,'exit');
  await send('Browser.close');
  await closed;
 }
 fs.rmSync(profile,{recursive:true,force:true,maxRetries:5});
}

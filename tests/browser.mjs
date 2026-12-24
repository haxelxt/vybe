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
async function tab(url,i,width,height,browserContextId){
 const {targetId}=await send('Target.createTarget',{url:'about:blank',browserContextId});
 const {sessionId:s}=await send('Target.attachToTarget',{targetId,flatten:true});
 await send('Runtime.enable',{},s);
 await send('Emulation.setDeviceMetricsOverride',{width,height,mobile:true,deviceScaleFactor:1},s);
 await send('Emulation.setTouchEmulationEnabled',{enabled:true},s);
 await send('Page.navigate',{url:url+i},s);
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
 await run.until("!!document.querySelector('main:not([hidden])')");
 assert.equal(await run('document.documentElement.scrollWidth'),width);
 return run;
}

async function protocol(url){
 const request=async(path,method,token,body,status=200)=>{
  const headers={'Content-Type':'application/json'};
  if(token)headers.Authorization='Bearer '+token;
  const res=await fetch(url+'/api/'+path,{method,headers,body:JSON.stringify(body)});
  const text=await res.text();
  assert.equal(res.status,status,path+' '+text);
  return status===200?JSON.parse(text):text;
 };
 const room={name:'Jazz',nickname:'Ada',minutes:15};
 const song={title:'Intro',artist:'The xx',cover:2};
 const a=await request('rooms','POST',null,room);
 const b=await request('rooms/'+a.code+'/join','POST',null,{nickname:'Bob'});
 assert.deepEqual((await request('room','GET',a.token)).totals,{participants:2,sharers:0,returns:0});
 assert.ok(!('totals' in await request('room?creator=true','GET',b.token)));
 const other=await request('rooms','POST',null,room);
 const lab=await request('lab','POST',null,room);
 await request('rooms/'+lab.code+'/join','POST',null,{nickname:'Bob'},404);
 assert.match(a.token,/^[A-F0-9]{64}$/);
 await request('room','GET',a.code,undefined,401);
 await request('0','GET',b.token,undefined,404);
 assert.equal(await request('me/song','PUT',b.token,{...song,id:0},400),'INVALID_REQUEST');
 const pin=await request('me/bridge','POST',a.token);
 const phone=await request('bridge/pair','POST',null,pin);
 await request('bridge/pair','POST',null,pin,401);
 await request('room','GET',phone.token,undefined,401);
 await request('bridge/playback','PUT',a.token,song,401);
 await request('bridge/playback','PUT',phone.token,song);
 assert.deepEqual((await request('room','GET',b.token)).songs,[song]);
 assert.deepEqual((await request('room','GET',other.token)).songs,[]);
 await request('me/song','PUT',a.token,{...song,title:'Manual'});
 await request('bridge/playback','PUT',phone.token,song,401);
 await request('me/song','DELETE',b.token);
 assert.equal((await request('room','GET',a.token)).me.song.title,'Manual');
 await request('me/leave','POST',a.token);
 await request('room','GET',a.token,undefined,401);
 const next=await request('rooms/'+a.code+'/join','POST',null,{nickname:'Ada'});
 assert.ok(!('totals' in await request('room','GET',next.token)));
 assert.deepEqual((await request('room','GET',b.token)).songs,[]);
}

async function scenario(width,height){
 const server=spawn(exe,[],{env:{...process.env,VYBE_PORT:'0'},windowsHide:true,stdio:['ignore','pipe','inherit']});
 const stopped=once(server,'exit');
 try{
  const lines=createInterface({input:server.stdout});
  const [line]=await Promise.race([once(lines,'line'),stopped]);
  const url=line.match(/http:\/\/127\.0\.0\.1:\d+/)[0];
  await protocol(url);
  let a=await tab(url,'/',width,height);
  for(const lang of ['en','it']){
   await a("$('#language').value='"+lang+"';$('#language').dispatchEvent(new Event('change'))");
   await wait(150);
   await a.until("document.documentElement.lang==='"+lang+"' && !!document.querySelector('main:not([hidden])')");
   const fits=async run=>{
    await run('document.fonts.ready.then(()=>true)');
    assert.deepEqual(await run(`[...document.querySelectorAll('body,button,article,dialog,label,h1,footer,select')].filter(e=>e.clientWidth && (e.scrollWidth>e.clientWidth+1 || e.getBoundingClientRect().right>innerWidth+1)).map(e=>e.outerHTML.slice(0,100))`),[]);
   };
   await fits(a);
   await a.tap('#create');
   await a.until("!$('#creating').hidden");
   await fits(a);
   await a("$('#nickname').value='Ada';$('#name').value='Friday';$('#enter').requestSubmit()");
   await a.until("!!view");
   await fits(a);
   assert.ok(await a("$('#current').scrollHeight<=$('#current').clientHeight"));
   const code=await a('view.code');
   const original=await a('session.token');
   await a.close();
   const other=await tab(url,'/',width,height);
   await other("$('#create').click();$('#nickname').value='Ada';$('#name').value='Other';$('#enter').requestSubmit()");
   await other.until('!!view');
   const second=await other('session');
   await other.close();
   a=await tab(url,'/?room='+code,width,height);
   await a.until('!!view');
   assert.equal(await a('session.token'),original);
   assert.equal(await a('view.totals.participants'),1);
   await a("$('#totals summary').click()");
   await fits(a);
   assert.equal(await a("restore('"+second.code+"').token"),second.token);
   const {browserContextId}=await send('Target.createBrowserContext');
   const b=await tab(url,'/?room='+code,width,height,browserContextId);
   await b("$('#language').value='"+lang+"';$('#language').dispatchEvent(new Event('change'))");
   await wait(150);
   await b.until("document.documentElement.lang==='"+lang+"' && !!document.querySelector('main:not([hidden])')");
   assert.equal(await b("$('#code').value"),code);
   await b("$('#nickname').value='Leo';$('#enter').requestSubmit()");
   await b.until('!!view');
   assert.notEqual(await a('session.token'),await b('session.token'));
   assert.ok(await b("$('#totals').hidden && !('totals' in view)"));
   await b.tap('#current');
   await b.until("$('#editor').open");
   await fits(b);
   await b("$('#title').value='X'.repeat(64);$('#artist').value='M83';$('#song').requestSubmit()");
   await b.until('!!view.me.song');
   await fits(b);
   await a.focus();
   await a.until("!!$('article button')");
   await fits(a);
   assert.deepEqual(await a('view.totals'),{participants:2,sharers:1,returns:0});
   await a("$('#totals').open=false;scrollTo(0,0)");
   await a.tap('article button');
   await a.until("$('#detail').open");
   await fits(a);
   await a("$('#detail').close()");
   if(width===320){
    await b("$('#current').click();$('#title').value='Midnight City';$('#song').requestSubmit()");
    await a.until("view.songs[0].title==='Midnight City'");
    const shot=await send('Page.captureScreenshot',{format:'png'},a.session);
    fs.writeFileSync(dir+'/room-'+lang+'.png',Buffer.from(shot.data,'base64'));
   }
   await b.focus();
   await b("$('#leave').click()");
   await b.until('!session');
   await b.close();
   await send('Target.disposeBrowserContext',{browserContextId});
   await a.focus();
   await a.until('view.songs.length===0');
   assert.deepEqual(await a('view.totals'),{participants:2,sharers:1,returns:0});
   await a("$('#leave').click()");
   await a.until('!session');
   assert.equal(await a("restore('"+code+"')"),null);
   assert.equal(await a("restore('"+second.code+"').token"),second.token);
  }
  await a.close();
  const lab=await tab(url,'/lab',width,height);
  await lab("$('#demo').click()");
  await lab.until("document.querySelectorAll('article').length===7");
  await lab('scrollTo(0,document.documentElement.scrollHeight)');
  await lab.until("$('article:last-child').getBoundingClientRect().bottom<=$('footer').getBoundingClientRect().top");
  server.kill();
  await stopped;
  await lab.until("$('#status').textContent===t('network')");
  await lab.close();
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

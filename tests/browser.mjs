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
 assert.deepEqual((await request('room','GET',a.token)).totals,{participants:2,sharers:0,returns:0,senders:0,pairs:0});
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
 const get=user=>request('room','GET',user.token);
 const note=(user,ref,listen,status=200)=>request('listens/'+ref+'/notes','POST',user.token,{listen},status);
 const reply=(user,ref,status=200)=>request('notes/'+ref+'/return','POST',user.token,undefined,status);
 const withdraw=(user,ref,status=200)=>request('notes/'+ref,'DELETE',user.token,undefined,status);
 const anonymous=view=>{
  assert.doesNotMatch(JSON.stringify(view),/Ada|Bob|Clara|nickname/);
  assert.deepEqual(Object.keys(view.me).sort(),['automatic','listen','pairing','song']);
  assert.deepEqual(Object.keys(view.notes).sort(),['names','received','resolved','sent']);
  assert.deepEqual(view.notes.names,[]);
  assert.deepEqual(view.notes.resolved,[]);
  for(const n of [...view.notes.sent,...view.notes.received]){
   assert.deepEqual(Object.keys(n).sort(),['expires_at','for_song','from_song','ref']);
   assert.match(n.ref,/^[A-F0-9]{32}$/);
   for(const track of [n.for_song,n.from_song])assert.deepEqual(Object.keys(track).sort(),['artist','cover','title']);
  }
  assert.ok(!JSON.stringify(view).includes(a.token) && !JSON.stringify(view).includes(b.token));
  for(const item of view.songs){
   assert.deepEqual(Object.keys(item).sort(),['artist','cover','noted','ref','title']);
   assert.match(item.ref,/^[A-F0-9]{32}$/);
  }
 };
 const initial=await get(b);
 anonymous(initial);
 const ref=initial.songs[0].ref;
 assert.deepEqual(initial.songs,[{...song,ref,noted:false}]);
 await request('bridge/playback','PUT',phone.token,song);
 assert.equal((await get(b)).songs[0].ref,ref);
 assert.equal(await note(a,ref,ref,409),'LISTEN_CHANGED');
 assert.equal(await note(b,ref,ref,409),'SHARE_REQUIRED');
 await note(phone,ref,ref,401);
 const c=await request('rooms/'+a.code+'/join','POST',null,{nickname:'Clara'});
 const shared=await request('me/song','PUT',b.token,{...song,title:'Second'});
 const second=shared.me.listen;
 assert.equal(await note(b,ref,ref,409),'YOUR_SONG_CHANGED');
 const sent=await note(b,ref,second);
 anonymous(sent);
 assert.equal(await note(b,ref,second,409),'NOTE_PENDING');
 const owner=await get(a);
 anonymous(owner);
 const incoming=owner.notes.received[0], outgoing=sent.notes.sent[0];
 assert.notEqual(incoming.ref,outgoing.ref);
 assert.ok(![ref,second].includes(incoming.ref));
 assert.equal(owner.totals.senders,1);
 await reply(c,incoming.ref,409);
 await withdraw(c,outgoing.ref,409);
 await reply(a,outgoing.ref,409);
 await withdraw(b,incoming.ref,409);
 await request('bridge/playback','PUT',phone.token,{...song,title:'New'});
 const newer=(await request('me/song','PUT',b.token,{title:'Third',artist:'Test',cover:4})).me.listen;
 assert.deepEqual((await get(a)).notes.received,[incoming]);
 assert.deepEqual(incoming.for_song,song);
 assert.deepEqual(incoming.from_song,{...song,title:'Second'});
 anonymous(await withdraw(b,outgoing.ref));
 await reply(a,incoming.ref,409);
 const nextRef=(await get(a)).me.listen;
 anonymous(await note(a,newer,nextRef));
 const mutual=await note(b,nextRef,newer);
 assert.equal(mutual.songs[0].nickname,'Ada');
 assert.equal((await get(a)).songs[0].nickname,'Bob');
 assert.equal((await get(a)).totals.pairs,1);
 anonymous(await get(c));
 assert.deepEqual((await get(other)).songs,[]);
 await request('me/song','PUT',a.token,{...song,title:'Manual'});
 const changed=(await get(b)).songs[0];
 assert.notEqual(changed.ref,ref);
 assert.equal(changed.noted,false);
 assert.equal(changed.nickname,'Ada');
 assert.equal(await note(b,ref,newer,409),'LISTEN_CHANGED');
 assert.equal((await get(a)).totals.senders,2);
 anonymous(await get(c));
 await request('bridge/playback','PUT',phone.token,song,401);
 await request('me/song','DELETE',b.token);
 assert.equal((await request('room','GET',a.token)).me.song.title,'Manual');
 await request('me/leave','POST',a.token);
 await request('room','GET',a.token,undefined,401);
 const next=await request('rooms/'+a.code+'/join','POST',null,{nickname:'Ada'});
 assert.ok(!('totals' in await request('room','GET',next.token)));
 assert.deepEqual((await get(b)).songs,[]);
 await request('me/song','PUT',next.token,song);
 const rejoined=await get(b);
 assert.ok(!('nickname' in rejoined.songs[0]));
 assert.deepEqual(rejoined.notes.names,['Ada']);
 anonymous(await get(next));

 // Stesse condizioni osservabili, cambia soltanto chi condivide il secondo brano.
 async function twoListens(samePerson){
  const first=await request('rooms','POST',null,room);
  const join=nickname=>request('rooms/'+first.code+'/join','POST',null,{nickname});
  const sender=await join('Bob'), third=await join('Clara');
  const share=(user,title)=>request('me/song','PUT',user.token,{...song,title});
  const mine=(await share(sender,'Mine')).me.listen;
  const send=async user=>{
   const target=(await get(user)).me.listen;
   const result=await note(sender,target,mine);
   anonymous(result);
   assert.ok(result.notes.sent.every(n=>n.ref!==mine && n.ref!==target));
   // Normalizziamo soltanto i valori casuali e gli orari, mantenendo le relazioni.
   return result;
  };
  await share(first,'One');
  const one=await send(first);
  if(!samePerson)await request('me/song','DELETE',first.token);
  const second=samePerson?first:third;
  await share(second,'Two');
  const two=await send(second);
  assert.equal(two.notes.sent.length,2);
  assert.notEqual(two.notes.sent[0].ref,two.notes.sent[1].ref);
  assert.equal(two.notes.sent[0].ref,one.notes.sent[0].ref);
  const ids=new Map();
  return JSON.parse(JSON.stringify([one,two],(key,v)=>{
   if(['expires_at','expires'].includes(key))return 0;
   if(['ref','code','listen'].includes(key)){
    if(!ids.has(v))ids.set(v,ids.size);
    return ids.get(v);
   }
   return v;
  }));
 }
 assert.deepEqual(await twoListens(true),await twoListens(false));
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
   assert.deepEqual(await a('view.totals'),{participants:2,sharers:1,returns:0,senders:0,pairs:0});
   await a("$('#totals').open=false;scrollTo(0,0)");
   await a.tap('article button');
   await a.until("$('#detail').open");
   await fits(a);
   await a("$('#detail').close()");
   if(width===320){
    await b("$('#current').click();$('#title').value='Midnight City';$('#song').requestSubmit()");
    await a.until("view.songs[0].title==='Midnight City'");
    await a("scrollTo(0,0)");
    await a.until("$('article .listener').getBoundingClientRect().bottom<=$('footer').getBoundingClientRect().top");
    await wait(100);
    const shot=await send('Page.captureScreenshot',{format:'png'},a.session);
    fs.writeFileSync(dir+'/room-'+lang+'.png',Buffer.from(shot.data,'base64'));
   }
   assert.ok(await a("!!$('article .listener .avatar') && !$('article').innerText.includes('Leo')"));
   assert.ok(await a("$('article .note').disabled && $('#reason').textContent===t('SHARE_REQUIRED')"));
   await a("$('#current').click();$('#title').value='Intro';$('#artist').value='The xx';$('#song').requestSubmit()");
   await a.until('!!view.me.song');
   await a.tap('article .note');
   await a.until("$('#confirmNote').open");
   assert.ok(await a("$('#disclosure').textContent.includes('Intro')"));
   await fits(a);
   if(width===320){
    const shot=await send('Page.captureScreenshot',{format:'png'},a.session);
    fs.writeFileSync(dir+'/confirm-'+lang+'.png',Buffer.from(shot.data,'base64'));
   }
   const target=await a("view.songs[0]");
   assert.equal(await a('savedTracks().length'),0);
   await a.tap('#sendNote');
   await a.until("$('#mail').open && !!$('.withdraw')");
   const snapshot=await a("savedTracks()[0].item");
   assert.deepEqual(snapshot,{title:target.title,artist:target.artist,cover:target.cover,room:'Friday',date:snapshot.date});
   assert.ok(Number.isFinite(snapshot.date));
   await fits(a);
   await a("$('#mail').close()");
   await b.focus();
   await b.until("view.notes.received.length===1 && !!$('article')");
   assert.ok(await b("!$('article').innerText.includes('Ada')"));
   await b.tap('#received');
   await b.until("$('#mail').open && !!$('#cards .primary')");
   assert.ok(await b("$('#cards').textContent.includes(t('warning'))"));
   await fits(b);
   if(width===320){
    const shot=await send('Page.captureScreenshot',{format:'png'},b.session);
    fs.writeFileSync(dir+'/notes-'+lang+'.png',Buffer.from(shot.data,'base64'));
   }
   await b("$('#mail').close();$('#current').click();$('#stop').click()");
   await b.until('!view.me.song');
   await b.tap('#received');
   await b.until("$('#mail').open && !!$('#cards .primary')");
   assert.equal(await b('savedTracks().length'),0);
   await b.tap('#cards .primary');
   await b.until("$('#cards .names')?.textContent==='Ada'");
   assert.equal(await b('savedTracks()[0].item.title'),'Intro');
   await fits(b);
   await b("$('#mail').close();$('#current').click();$('#title').value='Midnight City';$('#artist').value='M83';$('#song').requestSubmit()");
   await b.until('!!view.me.song');
   await a.focus();
   await a.until("$('article .listener')?.textContent.trim()==='Leo'");
   await fits(a);
   if(width===320){
    await a("scrollTo(0,0)");
    await a.until("$('article .listener').getBoundingClientRect().bottom<=$('footer').getBoundingClientRect().top");
    await wait(100);
    const shot=await send('Page.captureScreenshot',{format:'png'},a.session);
    fs.writeFileSync(dir+'/mutual-'+lang+'.png',Buffer.from(shot.data,'base64'));
   }
   assert.ok(await a("view.notes.sent.length===0 && view.notes.resolved.length===1"));
   assert.equal(await a("$('article .listener').textContent.trim()"),'Leo');
   await b.focus();
   await b("$('#current').click();$('#title').value='Outro';$('#artist').value='M83';choose(5);$('#song').requestSubmit()");
   await b.until("view.me.song.title==='Outro'");
   await a.focus();
   await a.until("view.songs[0]?.title==='Outro'");
   assert.deepEqual(await a("savedTracks()[0].item"),snapshot);
   await a.tap('article .note');
   await a.until("$('#confirmNote').open");
   await a.tap('#sendNote');
   await a.until("$('#mail').open && savedTracks().length===2");
   await a("$('#mail').close()");
   await b.focus();
   await b("$('#leave').click()");
   await b.until('!session');
   await b.close();
   await send('Target.disposeBrowserContext',{browserContextId});
   await a.focus();
   await a.until('view.songs.length===0');
   assert.deepEqual(await a('view.totals'),{participants:2,sharers:2,returns:0,senders:2,pairs:1});
   await a.tap('footer .library');
   await a.until("$('#discoveries').open");
   assert.deepEqual(await a("savedTracks()[1].item"),snapshot);
   assert.equal(await a("$('.discovery strong').textContent"),'Outro');
   assert.ok(await a("!$('#savedTracks').innerText.includes('Leo')"));
   await fits(a);
   await a("$('#discoveries').close()");
   await a("$('#leave').click()");
   await a.until('!session');
   await a.close();
   a=await tab(url,'/',width,height);
   await a.tap('#entry .library');
   await a.until("$('#discoveries').open");
   assert.deepEqual(await a("savedTracks()[1].item"),snapshot);
   await fits(a);
   if(width===320){
    const shot=await send('Page.captureScreenshot',{format:'png'},a.session);
    fs.writeFileSync(dir+'/discoveries-'+lang+'.png',Buffer.from(shot.data,'base64'));
   }
   await a.tap('.discovery button');
   await a.until('savedTracks().length===1');
   assert.deepEqual(await a("savedTracks()[0].item"),snapshot);
   await a.tap('#clearCollection');
   await a.until("$('#confirmClear').open");
   await fits(a);
   await a.tap('#cancelClear');
   await a.until("!$('#confirmClear').open");
   assert.equal(await a('savedTracks().length'),1);
   await a.tap('#clearCollection');
   await a.until("$('#confirmClear').open");
   await a.tap('#removeAll');
   await a.until("$('#savedTracks').innerText===t('emptyCollection')");
   await a("$('#discoveries').close()");
   assert.equal(await a('savedTracks().length'),0);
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

const timeout=setTimeout(()=>p.kill(),240000);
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

'use strict';
const lab=location.pathname==='/lab';
const invite=new URLSearchParams(location.search).get('room')?.toUpperCase();
const storage=lab?sessionStorage:localStorage;
const storageKey=code=>lab?'lab':'vybe.room.'+code;
function restore(code){
 if(!lab && !/^[A-F0-9]{8}$/.test(code))return null;
 return JSON.parse(storage.getItem(storageKey(code)));
}
let session=restore(invite);
let view,choice=0,busy=false,reading,lastList;
const statusText=key=>$('#status').textContent=key?t(key):'';

async function api(path,method='GET',body,signal){
 const headers={'Content-Type':'application/json'};
 if(session)headers.Authorization='Bearer '+session.token;
 const response=await fetch('/api/'+path,{method,headers,body:JSON.stringify(body),
 signal:signal?AbortSignal.any([signal,AbortSignal.timeout(8000)]):AbortSignal.timeout(8000)});
 if(!response.ok)throw new Error(await response.text());
 return response.json();
}
function reset(key){
 if(restore(session.code)?.token===session.token)storage.removeItem(storageKey(session.code));
 session=view=null;
 lastList=null;
 document.querySelectorAll('dialog').forEach(d=>d.close());
 $('#link').hidden=true;
 $('#list').replaceChildren();
 $('#cards').replaceChildren();
 $('#preview').replaceChildren();
 $('#feedback').textContent='';
 $('#disclosure').textContent='';
 $('#sendNote').onclick=null;
 $('#detail div').replaceChildren();
 $('#totals').open=false;
 document.querySelectorAll('#totals dd').forEach(el=>el.textContent='');
 $('#room').hidden=true;
 $('#entry').hidden=false;
 statusText(key);
}
function report(error){
 const key=Object.hasOwn(messages,error.message)?error.message:'network';
 if(session && ['ROOM_EXPIRED','INVALID_SESSION'].includes(key))return reset(key);
 if($('#confirmNote').open)$('#confirmNote').close();
 if($('#mail').open){$('#feedback').textContent=t(key);return}
 if($('#detail').open)$('#detail').close();
 if($('#editor').open)$('#editor [role=alert]').textContent=t(key);
 else statusText(key);
}
async function refresh(reopen=false){
 if(!session||busy||reading||document.hidden)return;
 const controller=new AbortController();
 reading=controller;
 try{
  const result=await api(reopen?'me/reopen':'room',reopen?'POST':'GET',undefined,controller.signal);
  if(!controller.signal.aborted)render(result);
 }catch(e){if(!controller.signal.aborted)report(e)}
 finally{if(reading===controller)reading=null}
}
async function action(task){
 if(busy)return;
 busy=true;
 reading?.abort();
 statusText('');
 $('#editor [role=alert]').textContent='';
 try{await task()}catch(e){report(e)}
 finally{busy=false}
}
function track(song){
 const box=document.createElement('span');
 box.innerHTML='<strong></strong><small></small>';
 box.firstChild.textContent=song.title;
 box.lastChild.textContent=song.artist;
 return box;
}
function listener(song){
 const label=document.createElement('span');
 label.className='listener';
 label.innerHTML=avatar(parseInt(song.ref.slice(0,4),16)%7);
 if(song.nickname)label.append(song.nickname);
 else {
  const anonymous=document.createElement('span');
  anonymous.className='sr';
  anonymous.textContent=t('anonymous');
  label.append(anonymous);
 }
 return label;
}
function element(tag,text,className){
 const el=document.createElement(tag);
 if(text)el.textContent=text;
 if(className)el.className=className;
 return el;
}
function snippet(label,song){
 const row=element('div',null,'snippet');
 row.innerHTML=cover(song.cover);
 row.append(track(song));
 const section=element('div');
 section.append(element('p',t(label)),row);
 return section;
}
let box='received';
function openMail(selected,message){
 box=selected;
 $('#feedback').textContent=message?t(message):'';
 drawMail();
 if(!$('#mail').open)$('#mail').showModal();
 $('#mail').scrollTop=0;
}
function drawMail(){
 document.querySelectorAll('[data-box]').forEach(el=>el.setAttribute('aria-pressed',el.dataset.box===box));
 const root=$('#cards');
 root.replaceChildren();
 const notes=view.notes;
 if(box==='resolved' && notes.names.length){
  root.append(element('p',notes.names.join(' · '),'names'));
 }
 if(!notes[box].length && !root.childElementCount)root.append(element('p',t('noNotes')));
 for(const n of [...notes[box]].reverse()){
  const card=element('section',null,'card');
  const outgoing=box==='sent'||n.outgoing;
  if(n.nickname)card.append(element('strong',n.nickname,'names'));
  card.append(snippet('forSong',n.for_song),snippet(outgoing?'yourHint':'fromSong',n.from_song));
  if(box!=='resolved'){
   const time=new Intl.DateTimeFormat(lang,{timeStyle:'short'}).format(n.expires_at);
   card.append(element('small',t('expiry')+' '+time));
   const button=element('button',t(outgoing?'withdraw':'returnNote'),outgoing?'withdraw':'primary');
   if(!outgoing){
    const warning=element('p',t('warning'));
    warning.id='warning-'+n.ref;
    button.setAttribute('aria-describedby',warning.id);
    card.append(warning);
   }
   button.onclick=()=>action(async()=>{
    const result=await api('notes/'+n.ref+(outgoing?'':'/return'),outgoing?'DELETE':'POST');
    render(result);
    openMail(outgoing?'sent':'resolved',outgoing?'withdrawn':'revealed');
    if(!outgoing)saveDiscovery(n.from_song,result.name);
   });
   card.append(button);
  }
  root.append(card);
 }
}
function confirmNote(song){
 const mine=view.me;
 $('#detail').close();
 $('#preview').replaceChildren(snippet('forSong',song),snippet('yourHint',mine.song));
 $('#disclosure').textContent=t('hint').replace('{song}',()=>mine.song.title);
 $('#consequence').textContent=t(song.nickname?'known':'mutual');
 $('#sendNote').onclick=()=>action(async()=>{
  const result=await api('listens/'+song.ref+'/notes','POST',{listen:mine.listen});
  $('#confirmNote').close();
  const revealed=result.songs.find(item=>item.ref===song.ref)?.nickname;
  render(result);
  openMail(revealed?'resolved':'sent',revealed&&!song.nickname?'revealed':'sentOK');
  saveDiscovery(song,result.name);
 });
 $('#confirmNote').showModal();
 $('#confirmNote').scrollTop=0;
}
function noteButton(song,expanded=false){
 const button=document.createElement('button');
 const label=t(song.noted?'sent':view.me.song?'send':'SHARE_REQUIRED');
 button.disabled=!song.noted&&!view.me.song;
 if(button.disabled)button.setAttribute('aria-describedby','reason');
 button.className='note';
 button.setAttribute('aria-label',label+' · '+song.title+' · '+song.artist);
 button.setAttribute('aria-pressed',song.noted);
 button.title=label;
 button.innerHTML='<svg aria-hidden="true" viewBox="0 0 24 24"><path d="M10 17V4l11-2v5l-8 1.5V17c0 3-2.7 5-6 5-2.5 0-4-1.3-4-3.2S5 15 8 15c.8 0 1.5.1 2 .3Z"/></svg>';
 if(expanded)button.append(t(song.noted?'sent':'send'));
 button.onclick=()=>{
  if(song.noted){$('#detail').close();openMail('sent')}
  else confirmNote(song);
 };
 return button;
}
function showDetail(song){
 const detail=$('#detail div');
 detail.innerHTML=cover(song.cover);
 detail.append(track(song),listener(song),noteButton(song,true));
 if(!view.me.song&&!song.noted)detail.append(element('p',t('SHARE_REQUIRED')));
 $('#detail').dataset.ref=song.ref;
}
function render(data){
 view=data;
 if($('#status').textContent===t('network'))statusText('');
 $('#entry').hidden=true;
 $('#room').hidden=false;
 $('#roomName').textContent=data.name;
 $('#expires').textContent=t('ends')+' '+new Intl.DateTimeFormat(lang,{dateStyle:'short',timeStyle:'short'}).format(data.expires);
 $('#roomCode').textContent=lab?t('lab'):data.code;
 $('#invite').hidden=lab;
 $('#totals').hidden=!data.totals;
 if(data.totals){
  for(const key of ['participants','sharers','senders','returns','pairs']){
   $('#'+key).textContent=data.totals[key].toLocaleString(lang);
  }
 }
 const state=JSON.stringify([data.songs,data.me,data.notes]);
 if(state===lastList)return;
 lastList=state;
 $('#received').textContent=t('received')+' · '+data.notes.received.length.toLocaleString(lang);
 $('#reason').textContent=t(data.me.song?'mutual':'SHARE_REQUIRED');
 if($('#mail').open)drawMail();
 if($('#detail').open){
  const selected=data.songs.find(song=>song.ref===$('#detail').dataset.ref);
  if(selected)showDetail(selected);
  else $('#detail').close();
 }
 const list=$('#list');
 list.textContent=data.songs.length?'':t('empty');
 for(const song of data.songs){
  const row=document.createElement('article');
  const button=document.createElement('button');
  button.innerHTML=cover(song.cover);
  const info=track(song);
  info.append(listener(song));
  button.append(info);
  button.onclick=()=>{
   showDetail(song);
   $('#detail').showModal();
  };
  row.dataset.ref=song.ref;
  row.append(button,noteButton(song));
  list.append(row);
 }
 const {song,automatic}=data.me;
 const current=$('#current');
 current.innerHTML=song?cover(song.cover):avatar(0);
 current.append(song?track(song):t(automatic?'auto':'share'));
 current.setAttribute('aria-label',t('mine')+' · '+(song?song.title+' · '+song.artist:t('share')));
 if(!data.me.pairing)$('#pin').textContent=automatic?t('auto'):'';
}
function choose(index){
 choice=index;
 document.querySelectorAll('#covers button').forEach((el,i)=>el.setAttribute('aria-pressed',i===index));
}
function enter(path,input,code){
 return action(async()=>{
  const previous=restore(code);
  session=previous||await api(path,'POST',input);
  storage.setItem(storageKey(session.code),JSON.stringify(session));
  if(!lab)history.replaceState(null,'','/?room='+session.code);
  render(previous?await api('me/reopen','POST'):await api('room'));
 });
}
async function init(){
 await translate();
 initDiscoveries();
 $('#received').onclick=()=>openMail('received');
 document.querySelectorAll('[data-box]').forEach(el=>el.onclick=()=>openMail(el.dataset.box));
 $('main').hidden=false;
 $('#code').value=invite||'';
 $('#demo').hidden=!lab;
 $('#enter').hidden=lab;
 $('#demo').onclick=()=>enter('lab',{name:t('lab'),nickname:t('lab'),minutes:180});
 $('#create').onclick=()=>{$('#joining').hidden=true;$('#creating').hidden=false;$('#name').focus()};
 $('#back').onclick=()=>{$('#creating').hidden=true;$('#joining').hidden=false};
 $('#enter').onsubmit=e=>{
  e.preventDefault();
  const nickname=$('#nickname').value;
  if($('#creating').hidden){
   const code=$('#code').value.trim().toUpperCase();
   if(!/^[A-F0-9]{8}$/.test(code))return statusText('ROOM_NOT_FOUND');
   enter('rooms/'+code+'/join',{nickname},code);
  }else enter('rooms',{nickname,name:$('#name').value,minutes:Number($('#minutes').value)});
 };
 $('#leave').onclick=()=>action(async()=>{
  await api('me/leave','POST');
  history.replaceState(null,'',location.pathname);
  reset();
  $('#creating').hidden=true;
  $('#joining').hidden=false;
 });
 $('#invite').onclick=async()=>{
  const link=$('#link');
  link.value=location.origin+'/?room='+view.code;
  try{await navigator.clipboard.writeText(link.value);statusText('copied')}
  catch{link.hidden=false;link.select()}
 };
 for(let i=0;i<7;i++){
  const button=document.createElement('button');
  button.type='button';
  button.innerHTML=cover(i);
  button.setAttribute('aria-label',t('cover')+' '+(i+1));
  button.onclick=()=>choose(i);
  $('#covers').append(button);
 }
 document.querySelectorAll('.close').forEach(b=>b.onclick=()=>b.closest('dialog').close());
 $('#current').onclick=()=>{
  const song=view.me.song;
  $('#title').value=song?.title||'';
  $('#artist').value=song?.artist||'';
  choose(song?.cover||0);
  $('#pin').textContent=view.me.automatic?t('auto'):'';
  $('#editor [role=alert]').textContent='';
  $('#editor').showModal();
 };
 function share(song){
  action(async()=>{
   render(await api('me/song',song?'PUT':'DELETE',song));
   $('#editor').close();
  });
 }
 $('#song').onsubmit=e=>{
  e.preventDefault();
  share({title:$('#title').value,artist:$('#artist').value,cover:choice});
 };
 $('#stop').onclick=()=>share();
 $('#pair').onclick=()=>action(async()=>{
  const {code}=await api('me/bridge','POST');
  lastList=null;
  $('#pin').textContent=t('pin')+' · '+code;
 });
 if(session)$('#entry').hidden=true;
 document.addEventListener('visibilitychange',()=>refresh(true));
 setInterval(refresh,1250);
 await refresh(true);
}
init();

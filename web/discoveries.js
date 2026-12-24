'use strict';

// Solo metadati musicali, nome della stanza e data. Nessun riferimento alla nota.
const discoveryPrefix='vybe.discovery.';
function discoveryKeys(){
 return Object.keys(storage).filter(key=>key.startsWith(discoveryPrefix));
}

function rememberTrack({title,artist,cover},room){
 const key=discoveryPrefix+JSON.stringify([room,title,artist]);
 if(storage.getItem(key)!==null)return 'alreadySaved';
 storage.setItem(key,JSON.stringify({title,artist,cover,room,date:Date.now()}));
 return 'savedTrack';
}

function saveDiscovery(song,room){
 let message;
 try{message=rememberTrack(song,room)}
 catch{message='saveFailed'}
 $('#feedback').append(' '+t(message));
}

function savedTracks(){
 return discoveryKeys().map(key=>{
  const item=JSON.parse(storage.getItem(key));
  if(!item||![item.title,item.artist,item.room].every(s=>typeof s==='string')||
     !Number.isInteger(item.cover)||item.cover<0||item.cover>6||
     !Number.isFinite(new Date(item.date).getTime()))return null;
  return {key,item};
 }).filter(Boolean).sort((a,b)=>b.item.date-a.item.date);
}

function drawDiscoveries(message){
 const list=$('#savedTracks');
 list.replaceChildren();
 $('#collectionStatus').textContent=message?t(message):'';
 $('#clearCollection').hidden=true;
 try{
  const tracks=savedTracks();
  if(!tracks.length)list.append(element('p',t('emptyCollection')));
  const date=new Intl.DateTimeFormat(lang,{dateStyle:'medium',timeStyle:'short'});
  for(const {key,item} of tracks){
   const row=element('section',null,'discovery');
   const music=element('div',null,'snippet');
   music.innerHTML=cover(item.cover);
   music.append(track(item));
   const meta=element('div',null,'meta');
   const origin=element('small',item.room);
   const time=element('time',date.format(item.date));
   time.dateTime=new Date(item.date).toISOString();
   origin.append(time);
   const remove=element('button',t('removeDiscovery'));
   remove.setAttribute('aria-label',[t('removeDiscovery'),item.title,item.artist,item.room].join(' · '));
   remove.onclick=()=>{
    try{
     storage.removeItem(key);
     drawDiscoveries('removed');
     (list.querySelector('button')||$('#discoveries .close')).focus();
    }catch{$('#collectionStatus').textContent=t('collectionFailed')}
   };
   meta.append(origin,remove);
   row.append(music,meta);
   list.append(row);
  }
  $('#clearCollection').hidden=!tracks.length;
 }catch{$('#collectionStatus').textContent=t('collectionFailed')}
}

function initDiscoveries(){
 $('#collectionInfo').textContent=t(lab?'labCollection':'localCollection');
 for(const button of document.querySelectorAll('.library')){
  button.onclick=()=>{
   drawDiscoveries();
   $('#discoveries').showModal();
   $('#discoveries').scrollTop=0;
  };
 }
 $('#clearCollection').onclick=()=>$('#confirmClear').showModal();
 $('#cancelClear').onclick=()=>$('#confirmClear').close();
 $('#removeAll').onclick=()=>{
  $('#confirmClear').close();
  try{
   for(const key of discoveryKeys())storage.removeItem(key);
   drawDiscoveries();
   $('#discoveries .close').focus();
  }catch{drawDiscoveries('collectionFailed')}
 };
 window.addEventListener('storage',event=>{
  if($('#discoveries').open && (!event.key||event.key.startsWith(discoveryPrefix)))drawDiscoveries();
 });
}

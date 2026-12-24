'use strict';
const messages={
 en:{live:'Now playing',about:'Songs shared by linked phones. Nicknames stay hidden.',
  empty:'No songs yet',start:'Open VYBE on your phone, start sharing and play a song.',
  network:'Server unreachable. Retrying automatically.',
  switch:'Italiano',avatars:['Headphones','Flower','Star','Cat']},
 it:{live:'In ascolto',about:'I brani condivisi dai telefoni collegati. I nomi restano nascosti.',
  empty:'Ancora nessun brano',start:'Apri VYBE sul telefono, avvia la condivisione e fai partire un brano.',
  network:'Server non raggiungibile. Nuovo tentativo automatico.',
  switch:'English',avatars:['Cuffie','Fiore','Stella','Gatto']}
};
// Android avatar number -> drawing in art.js.
const drawings=[0,1,3,6];
const $=selector=>document.querySelector(selector);
let lang=localStorage.getItem('language');
if(!Object.hasOwn(messages,lang))lang=/^it(-|$)/i.test(navigator.language)?'it':'en';
let songs=null,offline=false,reading=false;

// The same song always gets the same sleeve.
function sleeve({title,artist}){
 let hash=0;
 for(const c of title+'\n'+artist)hash=(hash*31+c.codePointAt(0))>>>0;
 return hash%7;
}

function row(song){
 const article=document.createElement('article');
 article.innerHTML=cover(sleeve(song))+'<div><strong></strong><small></small></div>'+avatar(drawings[song.avatar]);
 // Metadata comes from other people's phones: text only, never markup.
 article.querySelector('strong').textContent=song.title;
 article.querySelector('small').textContent=song.artist;
 const face=article.lastElementChild;
 face.removeAttribute('aria-hidden');
 face.setAttribute('role','img');
 face.setAttribute('aria-label',messages[lang].avatars[song.avatar]);
 return article;
}

function draw(){
 $('#status').textContent=offline?messages[lang].network:'';
 $('#empty').hidden=offline||!songs||songs.length>0;
 $('#list').replaceChildren(...(offline?[]:songs||[]).map(row));
}

function translate(){
 document.documentElement.lang=lang;
 document.title='VYBE · '+messages[lang].live;
 for(const el of document.querySelectorAll('[data-t]'))el.textContent=messages[lang][el.dataset.t];
 $('#language').textContent=messages[lang].switch;
 $('#language').lang=lang==='it'?'en':'it';
 draw();
}

async function refresh(){
 if(reading||document.hidden)return;
 reading=true;
 let next=null;
 try{
  const response=await fetch('/api/live',{signal:AbortSignal.timeout(8000)});
  if(response.ok)next=await response.json();
 }catch{}
 reading=false;
 const changed=offline!==(next===null)||JSON.stringify(next)!==JSON.stringify(songs);
 offline=next===null;
 songs=next;
 if(changed)draw();
}

$('#language').onclick=()=>{
 lang=lang==='it'?'en':'it';
 localStorage.setItem('language',lang);
 translate();
};
document.addEventListener('visibilitychange',refresh);
translate();
refresh();
setInterval(refresh,2000);

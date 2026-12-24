'use strict';
const $ = s=>document.querySelector(s);
let lang=localStorage.getItem('language')||(/^it(-|$)/i.test(navigator.language)?'it':'en');
let messages;
const t=key=>messages[key]??messages.INVALID_REQUEST;
async function translate(){
 messages=await (await fetch('/locales/'+lang+'.json')).json();
 document.documentElement.lang=lang;
 document.title=t('brand')+' · '+t('headline');
 for(const el of document.querySelectorAll('[data-t]'))el.textContent=t(el.dataset.t);
 for(const el of document.querySelectorAll('[data-label]'))el.setAttribute('aria-label',t(el.dataset.label));
 $('#language').value=lang;
}
$('#language').onchange=e=>{
 localStorage.setItem('language',e.target.value);
 location.reload();
};

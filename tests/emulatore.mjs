// Prova l'app Android vera in un emulatore, con un lettore musicale finto e il server locale.
//   node tests/emulatore.mjs           apre l'emulatore con le app installate, da usare a mano
//   node tests/emulatore.mjs --altro   apre un secondo telefono sullo stesso server, per provare note e chat
//   node tests/emulatore.mjs --breve   prova automatica senza finestra, solo l'essenziale: fino a note, chat e bozze
//   node tests/emulatore.mjs --breve "podcast"   come sopra, ma fino al passaggio con quel testo nel nome
//   node tests/emulatore.mjs --prova   prova automatica completa, circa 20 minuti: se la breve trova un problema
// Android 16 (API 36). VYBE_API=35 usa una versione precedente, se la sua immagine è installata.
// Usa JAVA_HOME e ANDROID_HOME, altrimenti gli strumenti in ../vybe-tools.
import {spawn,execFileSync} from 'node:child_process';
import {once} from 'node:events';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import {setTimeout as wait} from 'node:timers/promises';
import {bridge as connectBridge} from './ponte.mjs';
import {build as buildServer,command,isolated,start} from './server.mjs';
import {here,north,phone} from './simula.mjs';

const option=process.argv[2];
if(![undefined,'--altro','--breve','--prova'].includes(option)){
 console.error('Uso: node tests/emulatore.mjs [--altro | --breve [passaggio] | --prova]');
 process.exit(1);
}
// Ogni passaggio parte da dove finisce il precedente: la prova breve può fermarsi prima, non saltarne.
let last=null;
if(option==='--breve'){
 const plain=s=>s.toLowerCase().replaceAll('’',"'"),wanted=process.argv[3]||'conferma dopo l’uscita';
 const steps=Array.from(fs.readFileSync(new URL(import.meta.url),'utf8').matchAll(/^  await step\('([^']+)'/gm),m=>m[1]);
 last=steps.find(label=>plain(label).includes(plain(wanted)));
 if(!last){
  console.error('Nessun passaggio contiene "'+wanted+'". Ci sono:\n  '+steps.join('\n  '));
  process.exit(1);
 }
}
const auto=option==='--prova'||option==='--breve',other=option==='--altro',api=process.env.VYBE_API||'36';
// Un dispositivo per versione: cambiare API non riusa i dati di un altro Android.
const device=(auto?'vybe-prova':other?'vybe2':'vybe')+'-'+api;
const windows=process.platform==='win32',exe=windows?'.exe':'';
const tools=path.resolve('../vybe-tools'),env={...process.env};
if(!env.ANDROID_HOME){
 env.ANDROID_HOME=tools+'/sdk';
 env.ANDROID_USER_HOME=tools+'/android-home';
 env.GRADLE_USER_HOME=tools+'/gradle-home';
}
env.JAVA_HOME||=path.join(tools,fs.readdirSync(tools).find(name=>/^jdk-17.*\d$/.test(name)));
env.ANDROID_SDK_ROOT=env.ANDROID_HOME;
env.ANDROID_AVD_HOME=path.resolve('target/avd');
const adbPath=env.ANDROID_HOME+'/platform-tools/adb'+exe;
// Porte e dispositivi diversi: la prova automatica può girare mentre gli altri emulatori sono aperti.
const port=auto?5582:other?5584:5580,serial='emulator-'+port;
const adb=(...args)=>execFileSync(adbPath,['-s',serial,...args],{env,encoding:'utf8',timeout:120000,stdio:['ignore','pipe','pipe']});
const quote=value=>"'"+String(value).replaceAll("'","'\\''")+"'";
const shell=(...args)=>adb('shell',args.map(quote).join(' '));
const APP='lab.vybe',LISTENER='lab.vybe/lab.vybe.Bridge';

async function until(label,test,seconds=20){
 for(const end=Date.now()+seconds*1000;;await wait(300)){
  if(await test())return;
  if(Date.now()>end)assert.fail('Tempo scaduto: '+label);
 }
}

function build(){
 buildServer('target/emulatore');
 const args=['assembleDebug','--console=plain','-q'];
 if(windows)execFileSync('cmd.exe',['/c','.\\gradlew.bat',...args],{cwd:'android',env,stdio:'inherit'});
 else execFileSync('./gradlew',args,{cwd:'android',env,stdio:'inherit'});
}

function createDevice(){
 const dir=`${env.ANDROID_AVD_HOME}/${device}.avd`;
 if(fs.existsSync(dir+'/config.ini'))return;
 fs.mkdirSync(dir,{recursive:true});
 fs.writeFileSync(`${env.ANDROID_AVD_HOME}/${device}.ini`,`avd.ini.encoding=UTF-8\npath=${dir}\ntarget=android-${api}\n`);
 fs.writeFileSync(dir+'/config.ini',`AvdId=${device}
avd.ini.displayname=${device}
abi.type=x86_64
hw.cpu.arch=x86_64
hw.cpu.ncore=4
hw.ramSize=2048
hw.lcd.width=1080
hw.lcd.height=2280
hw.lcd.density=420
hw.keyboard=yes
hw.mainKeys=no
hw.gpu.enabled=yes
hw.gpu.mode=auto
disk.dataPartition.size=2G
image.sysdir.1=system-images/android-${api}/default/x86_64/
tag.id=default
`);
}

async function startEmulator(){
 createDevice();
 execFileSync(adbPath,['start-server'],{env,stdio:'ignore'});
 const log=fs.openSync('target/emulatore/emulatore-'+port+'.log','w');
 const child=spawn(env.ANDROID_HOME+'/emulator/emulator'+exe,['-avd',device,'-port',String(port),'-no-snapshot','-no-boot-anim',
  '-no-audio','-no-metrics',...(auto?['-no-window','-read-only']:[])],{env,stdio:['ignore',log,log]});
 let running=true;
 const closed=once(child,'exit').then(()=>{running=false});
 const stop=async()=>{
  if(running){try{adb('emu','kill')}catch{child.kill()}}
  await closed;
 };
 try{
  await until('avvio di Android',()=>{
   assert.ok(running,'L’emulatore si è chiuso: vedi target/emulatore/emulatore-'+port+'.log');
   try{return shell('getprop','sys.boot_completed').trim()==='1'&&shell('pm','path','android').includes('package:')}catch{return false}
  },240);
 }catch(error){await stop();throw error}
 return {closed,stop};
}

function install(url){
 for(const apk of ['android/build/outputs/apk/debug/vybe-debug.apk','android/finto/build/outputs/apk/debug/finto-debug.apk'])
  adb('install','-r',apk);
 connect(url);
 adb('emu','geo','fix',String(here.lon),String(here.lat));
}
const connect=url=>adb('reverse','tcp:4317','tcp:'+new URL(url).port);
// Rimuovere l'inoltro non chiude le connessioni già aperte: serve interrompere adb, come staccando il cavo.
async function unplug(){
 adb('reverse','--remove','tcp:4317');
 adb('reconnect');
 await until('ritorno di adb',()=>{try{return shell('echo','ok').trim()==='ok'}catch{return false}},60);
 assert.equal(adb('reverse','--list').trim(),'');
}
const openApp=()=>shell('am','start','-W','-n','lab.vybe/.Nearby');

// Comanda il lettore finto, che va in primo piano e lascia VYBE in background.
function player(song,playing=true){
 const extras=song?['--es','title',song.title,'--es','artist',song.artist,'--es','genre',song.genre||'']:[];
 shell('am','start','-W','-n','deezer.android.app/lab.vybe.finto.Lettore',...extras,'--ez','playing',playing);
}

function nodes(){
 let xml='';
 try{
  shell('uiautomator','dump','/data/local/tmp/ui.xml');
  xml=shell('cat','/data/local/tmp/ui.xml');
 }catch{} // Schermata in movimento: chi chiama riprova.
 const plain=s=>s.replace(/&#(\d+);/g,(_,n)=>String.fromCodePoint(n)).replaceAll('&quot;','"').replaceAll('&lt;','<').replaceAll('&gt;','>').replaceAll('&amp;','&');
 return Array.from(xml.matchAll(/<node ([^>]*)>/g),([,raw])=>{
  const node=Object.fromEntries(Array.from(raw.matchAll(/([\w-]+)="([^"]*)"/g),m=>[m[1],plain(m[2])]));
  const [x1,y1,x2,y2]=node.bounds.match(/\d+/g).map(Number);
  return {...node,x:Math.round((x1+x2)/2),y:Math.round((y1+y2)/2),visible:y2-y1>40};
 });
}
const find=label=>nodes().find(n=>n.visible&&(n.text===label||n['content-desc']===label||n.hint===label||n['resource-id'].endsWith('/'+label)));

// Cerca verso il basso, poi verso l'alto. Un pulsante che sporge appena in alto finisce sotto
// la barra di stato, che riceverebbe il tocco al suo posto.
const STATUS_BAR=80;
// La tastiera copre i pulsanti e uiautomator non lo segnala. Se è aperta, Indietro chiude solo quella.
const keyboard=()=>shell('dumpsys','input_method').includes('mInputShown=true');
async function tap(label){
 if(keyboard()){
  shell('input','keyevent','BACK');
  await until('chiusura della tastiera',()=>!keyboard());
  await wait(400);
 }
 for(let n=0;n<14;n++){
  const node=find(label);
  if(node&&node.y>STATUS_BAR){shell('input','tap',node.x,node.y);await wait(400);return}
  const [from,to]=n<7?[1300,700]:[700,1300];
  shell('input','swipe',540,from,540,to,300);
  await wait(300);
 }
 assert.fail('Non trovo sullo schermo: '+label);
}

// Solo per VYBE. Vuoto: la lingua dell'emulatore, inglese.
const language=(code='')=>shell('cmd','locale','set-app-locales',APP,'--user','current','--locales',code);

const prefs=()=>shell('run-as',APP,'sh','-c','cat shared_prefs/vybe.xml 2>/dev/null || true');

const notices=()=>shell('cmd','notification','list').split('\n').filter(line=>line.includes('|'+APP+'|'));

const screenshot=name=>fs.writeFileSync(`target/emulatore/${name}.png`,
 execFileSync(adbPath,['-s',serial,'exec-out','screencap','-p'],{env,maxBuffer:1<<26}));

function strings(language=''){
 const xml=fs.readFileSync(`android/src/main/res/values${language}/strings.xml`,'utf8');
 return Object.fromEntries(Array.from(xml.matchAll(/<string name="([^"]+)">([^<]*)</g),m=>[m[1],m[2]]));
}

const ENOUGH=Symbol('fine della prova breve');
async function check(server,bridge){
 const t=strings();
 const live=async()=>(await fetch(server.url+'/api/live',{signal:AbortSignal.timeout(2500)})).json();
 const shows=async(song,seconds)=>until(song?'brano '+song.title:'elenco vuoto',async()=>{
  const list=await live();
  return song?list.length===1&&list[0].title===song.title&&list[0].artist===song.artist&&list[0].avatar===2:list.length===0;
 },seconds);
 const step=async(label,action)=>{
  const start=Date.now();
  await action();
  console.log(`✔ ${label} (${Math.round((Date.now()-start)/1000)} s)`);
  if(label===last)throw ENOUGH;
 };
 const [friend,stranger,far]=[0,1,4].map(n=>phone(server.url,n));
 const one={title:'Midnight City',artist:'M83'},two={title:'La cura è "L\'amore" & altro',artist:'Björk'};
 try{
  shell('settings','put','secure','show_ime_with_hard_keyboard','0');
  await step('senza permesso la condivisione non parte',async()=>{
   openApp();
   await tap(t.adult);
   await tap(t.name);
   shell('input','text','Echo');
   await tap(t.avatar_2);
   await tap('Deezer');
   await tap(t.enable);
   assert.ok(find(t.enable),'La registrazione è proseguita senza permesso');
   player(one);
   await wait(2000);
   assert.deepEqual(await live(),[]);
  });
  await step('con il permesso il brano arriva al server',async()=>{
   shell('cmd','notification','allow_listener',LISTENER);
   openApp();
   await until('permesso attivo',async()=>!!find(t.connected)||(shell('input','swipe',540,1300,540,700,300),false));
   await tap(t.enable);
   await shows(one);
   // Dopo la registrazione si apre la pagina dei vicini, che chiede la posizione.
   await until('richiesta della posizione',()=>!!find(t.location_allow));
  });
  await step('persone vicine: affinità in cima, gli altri visibili, chi è lontano no',async()=>{
   await tap(t.location_allow);
   await until('finestra di Android',()=>!!find('permission_allow_foreground_only_button'));
   await tap('permission_allow_foreground_only_button');
   // Compare solo dopo la posizione, una volta sola.
   await until('proposta delle notifiche',()=>!!find(t.notices_allow),40);
   await tap(t.notices_allow);
   await until('finestra delle notifiche',()=>!!find('permission_allow_button'));
   await tap('permission_allow_button');
   for(const [p,song,place] of [[friend,{title:'Wait',artist:'M83'},north(30)],
    [stranger,{title:'Dreams',artist:'Fleetwood Mac'},north(60)],[far,{title:'Redbone',artist:'Childish Gambino'},north(300)]]){
    assert.equal(await p.send(song),204);
    assert.equal((await p.nearby(place)).status,200);
   }
   await until('due persone vicine',()=>!!find('Wait')&&!!find('Dreams'),40);
   assert.ok(find('Wait').y<find('Dreams').y);
   assert.ok(find(t.match_artist));
   assert.ok(!find('Redbone'));
   screenshot('vicini');
  });
  await step('nota dall’app, risposta e chat',async()=>{
   await tap('Wait');
   await tap(t.note);
   shell('input','text','Ciao');
   await tap(t.send);
   await until('nota ricevuta',async()=>(await friend.nearby()).data.chats.length===1);
   await until('attesa della risposta',()=>!!find(t.note_waiting));
   const [note]=(await friend.nearby()).data.chats;
   assert.deepEqual([note.name,note.messages[0].text],[null,'Ciao']);
   await friend.write(note.person,'Eccomi');
   await until('chat aperta',()=>!!find('Eccomi')&&!!find(friend.name));
   screenshot('chat');
   await tap(t.back);
  });
  const texts=async()=>(await friend.nearby()).data.chats[0].messages.map(m=>m.text);
  const notes=()=>bridge.seen.filter(r=>r.path.endsWith('/note'));
  await step('i messaggi non aspettano il polling e restano in ordine',async()=>{
   await tap('Wait');
   bridge.set({slow:2200});
   const sent=[];
   // Con una sola fila un messaggio non arriverebbe mai mentre un aggiornamento è in corso.
   while(sent.length<3||!notes().slice(-sent.length).some(r=>r.polling)){
    assert.ok(sent.length<12,'Nessun messaggio durante un aggiornamento');
    sent.push('Numero'+(sent.length+1));
    const before=notes().length;
    await tap(t.message);
    shell('input','text',sent.at(-1));
    await tap(t.send);
    await until('messaggio inviato',()=>notes().length>before);
   }
   bridge.set({slow:0});
   await until('messaggi arrivati',async()=>(await texts()).length===2+sent.length);
   assert.deepEqual(await texts(),['Ciao','Eccomi',...sent]);
  });
  const field=()=>nodes().find(n=>n.class.endsWith('EditText'))?.text;
  const empty=()=>['',t.message].includes(field());
  const back=async()=>{await tap(t.back);await until('uscita dalla chat',()=>!!find(t.nearby))};
  const enter=async()=>{await tap(friend.name);await until('chat aperta',()=>field()!==undefined)};
  await step('risposta persa: si esce, si rientra, si ripete l’invio e il messaggio resta uno',async()=>{
   const before=await texts();
   bridge.set({lose:'/note'});
   await tap(t.message);
   shell('input','text','Unico');
   const first=notes().length;
   await tap(t.send);
   await until('messaggio arrivato, risposta persa',async()=>(await texts()).length===before.length+1);
   await wait(3500);
   assert.equal(field(),'Unico','Il testo non è più da inviare');
   await back();
   await enter();
   assert.equal(field(),'Unico','La bozza si è persa uscendo');
   await tap(t.send);
   await until('invio confermato',()=>notes().length>=first+2&&!!find(t.message));
   const [one,two]=notes().slice(first).map(r=>JSON.parse(r.body));
   assert.deepEqual(one,two);
   assert.deepEqual(await texts(),[...before,'Unico']);
   await until('campo vuoto',empty);
  });
  await step('conferma dopo l’uscita: toglie la bozza inviata, non un testo più recente',async()=>{
   const before=await texts();
   // Tocca Invia, scrive altro ed esce prima che arrivi la conferma. La pausa lascia elaborare il tocco.
   const sendAndLeave=async(text,more)=>{
    await tap(t.message);
    shell('input','text',text);
    if(keyboard()){shell('input','keyevent','BACK');await until('chiusura della tastiera',()=>!keyboard());await wait(400)}
    const all=nodes(),[go,out]=[t.send,t.back].map(label=>all.find(n=>n['content-desc']===label));
    const first=notes().length;
    bridge.set({late:2000});
    adb('shell',`input tap ${go.x} ${go.y}; sleep 0.4; ${more?`input text ${more}; `:''}input tap ${out.x} ${out.y}`);
    await wait(50);
    assert.equal(notes().length,first+1);
    assert.equal(notes().at(-1).status,undefined,'La conferma è arrivata prima dell’uscita');
    await until('conferma',()=>notes().at(-1).status===204);
    bridge.set({late:0});
    await until('uscita dalla chat',()=>!!find(t.nearby));
    await enter();
   };
   await sendAndLeave('Tardi');
   assert.ok(empty(),'La bozza inviata è rimasta: '+field());
   await sendAndLeave('Prima','Dopo');
   assert.equal(field(),'PrimaDopo');
   await tap(t.send);
   await until('campo vuoto',empty);
   assert.deepEqual(await texts(),[...before,'Tardi','Prima','PrimaDopo']);
  });
  await step('l’app rimanda la versione delle chat che ha già',async()=>{
   await until('aggiornamento con la versione',()=>JSON.parse(bridge.seen.filter(r=>r.path.endsWith('/nearby')).at(-1).body).since);
   await tap(t.back);
  });
  await step('server muto: i tentativi si diradano, poi si riparte',async()=>{
   const start=Date.now();
   bridge.set({down:true});
   await wait(50000);
   const times=bridge.seen.filter(r=>r.at>start&&r.path.endsWith('/nearby')).map(r=>r.at);
   const gaps=times.slice(1).map((at,n)=>Math.round((at-times[n])/1000));
   console.log('  secondi tra i tentativi: '+gaps.join(', '));
   assert.ok(gaps.length>=3&&gaps.length<=8,String(gaps));
   assert.ok(gaps.at(-1)>=gaps[0]*3,String(gaps));
   bridge.set({down:false});
   shell('input','keyevent','HOME');
   openApp(); // Riaprire VYBE non aspetta il prossimo tentativo.
   await until('di nuovo attiva',()=>!!find(t.nearby)&&!find(t.offline),20);
   for(const [p,song,place] of [[friend,{title:'Wait',artist:'M83'},north(30)],[stranger,{title:'Dreams',artist:'Fleetwood Mac'},north(60)]]){
    assert.equal(await p.send(song),204);
    await p.nearby(place);
   }
   await until('persone di nuovo visibili',()=>!!find('Dreams'),40);
  });
  // Le richieste di aggiornamento partite da qui in poi, e se Android sta dando la posizione a VYBE.
  const updates=from=>bridge.seen.slice(from).filter(r=>r.path.endsWith('/nearby')&&r.status===200).map(r=>JSON.parse(r.body));
  // Solo le richieste attive: più sotto dumpsys elenca anche quelle passate.
  const locating=()=>shell('dumpsys','location').split('\n').some(line=>/^\s+\d+\/lab\.vybe\/\S+ Request\[/.test(line));
  const readable=Number(api)>=31; // Prima di Android 12 l'elenco ha un altro formato.
  const position=async(label,wanted)=>{
   const from=bridge.seen.length;
   await until('aggiornamenti da '+label,()=>updates(from).length>=3);
   const places=updates(from).map(r=>r.place);
   assert.ok(places.every(place=>!!place===wanted),label+': '+JSON.stringify(places));
   if(readable)assert.equal(locating(),wanted,label+': localizzazione');
  };
  await step('segnalazione con blocco, poi sblocco dal profilo: lì la posizione non parte',async()=>{
   const song={title:'Dreams',artist:'Fleetwood Mac'};
   assert.equal(await stranger.send(song),204);
   await position('Intorno a te',true);
   await tap('Dreams');
   await position('una conversazione',true);
   await tap(t.more);
   screenshot('opzioni');
   await tap(t.report);
   await tap(t.report_spam);
   await until('conferma della segnalazione',()=>!!find(t.report_confirm));
   screenshot('segnalazione');
   await tap('button1'); // Android scrive in maiuscolo i pulsanti delle finestre.
   await until('persona nascosta',()=>!!find(t.nearby)&&!find('Dreams'));
   assert.deepEqual((await stranger.nearby()).data.people.filter(p=>p.title===one.title),[]);
   await tap(t.profile);
   await tap(t.blocked);
   await until('persona bloccata',()=>!!find('Was playing Dreams, Fleetwood Mac'));
   screenshot('bloccate');
   await position('Persone bloccate',false);
   await tap(t.unblock);
   await until('conferma dello sblocco',()=>!!find(t.unblock_title));
   await tap('button1');
   await until('elenco dei blocchi vuoto',()=>!!find(t.blocked_none));
   await tap(t.back);
   await tap(t.closed);
   await until('conversazioni chiuse',()=>!!find(t.closed_none));
   await position('Conversazioni chiuse',false);
   await tap(t.back);
   shell('input','keyevent','BACK');
   assert.equal(await stranger.send(song),204);
   await until('persona di nuovo visibile',()=>!!find('Dreams'));
   await position('Intorno a te, al ritorno',true);
   await Promise.all([friend,stranger,far].map(p=>p.send(null)));
   await shows(one);
  });
  await step('cambio di brano con VYBE in background',async()=>{player(two);await shows(two)});
  await step('notifica di un messaggio con VYBE in background',async()=>{
   const [{person}]=(await friend.nearby()).data.chats;
   assert.deepEqual(notices(),[]);
   assert.equal((await friend.write(person,'Ci sei ancora')).status,204);
   await until('notifica',()=>notices().length===1,45);
   shell('cmd','statusbar','expand-notifications');
   await until('testo della notifica',()=>!!find('Ci sei ancora')&&!!find(friend.name));
   screenshot('notifica');
   await tap('Ci sei ancora');
   await until('chat aperta dalla notifica',()=>!!find(t.message)&&!!find('Eccomi'));
   await until('notifica rimossa',()=>notices().length===0);
   await tap(t.back);
   await until('ritorno a Intorno a te',()=>!!find(t.nearby));
  });
  await step('il podcast non viene condiviso',async()=>{player({title:'Notizie',artist:'Radio',genre:'Podcast'});await shows(null)});
  await step('pausa e ripresa dal lettore',async()=>{
   player(one);await shows(one);
   player(null,false);await shows(null);
   player(null,true);await shows(one);
  });
  await step('server irraggiungibile senza un brano: il profilo lo segnala, poi torna da solo',async()=>{
   const sent=from=>bridge.seen.slice(from).filter(r=>r.path.endsWith('/playback'));
   const shown=async(text,seconds)=>{
    const start=Date.now();
    await until(text,()=>!!find(text),seconds);
    console.log(`  dopo ${Math.round((Date.now()-start)/1000)} s: ${text}`);
   };
   player(null,false);await shows(null);
   openApp();
   await tap(t.profile);
   await shown(t.ready,10);
   const start=Date.now();
   bridge.set({down:true});
   await shown(t.failed,20);
   screenshot('profilo-senza-server');
   // Le attese crescono: la prima è di 15-18 secondi, la seconda di 30-36.
   const tries=()=>sent(0).filter(r=>r.at>start).map(r=>r.at);
   await until('altri due tentativi',()=>tries().length>=3,65);
   const [lost,first,second]=tries();
   assert.ok(first-lost<20000&&second-first>25000,`${first-lost} ${second-first}`);
   bridge.set({down:false});
   await shown(t.ready,80);
   // A schermata chiusa niente più controlli, né dopo una risposta né dopo un errore.
   const quiet=async()=>{
    shell('input','keyevent','HOME');
    await wait(1000);
    const from=bridge.seen.length;
    await wait(25000);
    assert.deepEqual(sent(from),[]);
   };
   await quiet();
   openApp(); // Torna sul profilo, che era rimasto aperto.
   await shown(t.ready,10);
   bridge.set({down:true});
   await shown(t.failed,20);
   await quiet();
   bridge.set({down:false});
   openApp();
   await shown(t.ready,10);
   shell('input','keyevent','BACK');
   await until('ritorno a Intorno a te',()=>!!find(t.nearby));
   player(null,true);await shows(one);
  });
  await step('server di nuovo acceso con un brano: riaprire il profilo ricontrolla subito',async()=>{
   const since=(path,at)=>bridge.seen.filter(r=>r.at>at&&r.path.endsWith(path)).map(r=>r.at);
   openApp();
   await tap(t.profile);
   await until('brano inviato',()=>!!find(t.sent));
   const start=Date.now();
   bridge.set({down:true});
   player(two);
   openApp(); // Torna sul profilo.
   await until('avviso',()=>!!find(t.failed));
   // Dopo tre tentativi il prossimo è ad almeno 60 secondi dall'ultimo. Lo stesso vale per il
   // controllo in background dopo due: se trovasse il server, farebbe riprovare anche il brano.
   const lost=()=>since('/playback',start),polls=()=>since('/nearby',start);
   await until('tentativi falliti',()=>lost().length>=3&&polls().length>=2,90);
   assert.ok(find(t.failed));
   shell('input','keyevent','HOME');
   bridge.set({down:false});
   const back=Date.now(),next=Math.min(lost().at(-1),polls().at(-1))+60000;
   assert.ok(next-back>12000,'Il prossimo tentativo è troppo vicino: '+(next-back));
   openApp();
   await until('avviso sparito',()=>!!find(t.sent),8);
   await until('richiesta annotata',()=>since('/playback',back).length>0);
   const [again]=since('/playback',back);
   console.log(`  riprovato dopo ${again-back} ms, ${Math.round((next-again)/1000)} s prima del previsto`);
   assert.deepEqual(since('/nearby',back).filter(at=>at<again),[]);
   await shows(two);
   // Con l'ultimo invio riuscito, riaprire il profilo non aggiunge richieste.
   shell('input','keyevent','HOME');
   await wait(1000);
   const quiet=Date.now();
   openApp();
   await wait(5000);
   assert.ok(find(t.sent));
   assert.deepEqual(since('/playback',quiet),[]);
   shell('input','keyevent','BACK');
   await until('ritorno a Intorno a te',()=>!!find(t.nearby));
   player(one);await shows(one);
  });
  await step('dopo 110 secondi il brano è ancora visibile',async()=>{
   for(const end=Date.now()+110000;Date.now()<end;await wait(2000))assert.equal((await live())[0]?.title,one.title);
  });
  await step('processo terminato: Android riavvia l’ascolto con la stessa identità',async()=>{
   const pid=shell('pidof',APP).trim();
   shell('run-as',APP,'kill','-9',pid);
   await until('riavvio del processo',()=>{try{const now=shell('pidof',APP).trim();return now&&now!==pid}catch{return false}},60);
   player(two);
   await shows(two,60);
  });
  await step('USB scollegato: il brano scade, poi torna da solo',async()=>{
   await unplug();
   player(one);
   await wait(3000);
   assert.equal((await live())[0]?.title,two.title);
   await shows(null,110);
   connect(bridge.url);
   await shows(one,160); // Dopo tanti tentativi falliti l'attesa arriva a due minuti.
  });
  await step('pausa e ripresa da VYBE',async()=>{
   // Dopo il riavvio del processo i messaggi già letti non tornano come notifiche.
   assert.deepEqual(notices(),[]);
   openApp();
   await tap(t.profile);
   await tap(t.pause);await shows(null);
   shell('input','keyevent','BACK');
   // Nel riquadro e in basso, dove un brano non servirebbe.
   await until('pausa anche in basso',()=>nodes().filter(n=>n.text===t.paused).length===2);
   assert.ok(!find(t.silent));
   screenshot('pausa');
   await tap(t.resume);await shows(one);
   await until('in basso torna il brano',()=>!!find(one.title)&&!find(t.paused));
   await tap(t.profile);
  });
  await step('app musicale deselezionata',async()=>{
   await tap('Deezer');await shows(null);
   await tap('Deezer');await tap(t.resume);await shows(one);
  });
  await step('troppe zone in poco tempo: un messaggio chiaro, poi torna da solo',async()=>{
   const go=place=>adb('emu','geo','fix',String(place.lon),String(place.lat));
   shell('input','keyevent','BACK'); // Dal profilo a Intorno a te.
   await until('posizione attiva',()=>!!find(t.alone),40);
   // Circa 270 km/h: la velocità è ammessa, le zone nuove no.
   for(let n=1;n<=12;n++){go(north(n*300));await wait(4000)}
   await until('limite raggiunto',()=>!!find(t.limited),50);
   assert.ok(!find(t.offline));
   screenshot('limite');
   // Le zone già viste sono gratuite: basta tornare indietro.
   go(here);
   await until('di nuovo attivo',()=>!!find(t.alone),120);
  });
  await step('server riavviato: chat e profilo restano, il brano torna da solo',async()=>{
   await server.stop();
   Object.assign(server,await start('target/emulatore','0',own.env));
   friend.move(server.url);
   bridge.set({target:server.url});
   assert.deepEqual(await live(),[]);
   await shows(one,60);
   assert.equal((await friend.nearby()).data.chats.length,1);
   await until('chat ancora aperta',()=>!!find(friend.name),20);
  });
  // Dopo il riavvio, che cambia l'indirizzo del server.
  const blocker=phone(server.url,2);
  const moderate=(...args)=>command('target/emulatore',own.env,...args);
  const reopen=()=>{shell('input','keyevent','HOME');openApp()};
  await step('esclusione con l’app aperta: messaggio chiaro e nessun tentativo',async()=>{
   assert.match(moderate('escludi',1),/esclusa/); // La prima persona registrata.
   await until('spiegazione',()=>!!find(t.excluded),20);
   screenshot('escluso');
   assert.deepEqual(await live(),[]);
   await wait(2000);
   const before=bridge.seen.length;
   player(two);
   await wait(60000);
   assert.deepEqual(bridge.seen.slice(before).map(r=>r.path),[]);
   // Riaprire ricontrolla una volta.
   reopen();
   await until('ancora esclusa',()=>bridge.seen.length>before&&!!find(t.excluded));
   await wait(10000);
   assert.ok(bridge.seen.length-before<=2,JSON.stringify(bridge.seen.slice(before)));
   player(null,false);
   openApp();
   await until('esclusione anche in basso',()=>nodes().filter(n=>n.text===t.excluded).length===2);
   assert.ok(!find(t.silent));
   screenshot('escluso-in-basso');
   player(null,true);
   assert.match(moderate('riammetti',1),/riammessa/);
   reopen();
   await shows(two,30);
   await until('chat di nuovo presente',()=>!!find(friend.name),20);
   player(one);
   await shows(one);
   openApp();
  });
  await step('conversazioni chiuse: un blocco e un profilo cancellato si segnalano, in due lingue',async()=>{
   const leaver=phone(server.url,5),it=strings('-it');
   const meet=async(p,song,place,text)=>{
    assert.equal(await p.send(song),204);
    let mine;
    await until('incontro',async()=>mine=(await p.nearby(place)).data.people.find(o=>o.title===one.title));
    assert.equal((await p.write(mine.person,text)).status,204);
    return mine.person;
   };
   const mine=await meet(blocker,{title:'Intro',artist:'The xx'},north(20),'Ti trovo');
   await meet(leaver,{title:'Teardrop',artist:'Massive Attack'},north(40),'So dove abiti');
   // Con chi blocca la chat è aperta e il nome resta, con l'altro c'è solo la sua nota.
   await until('nota ricevuta',()=>!!find('Ti trovo'),40);
   await tap('Ti trovo');
   await tap(t.reply);
   shell('input','text','Smettila');
   await tap(t.send);
   await until('chat aperta',()=>!!find(blocker.name)&&!!find(t.message));
   await tap(t.back);
   assert.equal((await blocker.act(mine,'block')).status,204);
   assert.equal((await leaver.leave()).status,204);
   await until('conversazioni sparite',()=>!!find(t.nearby)&&!find(blocker.name)&&!find('Ti trovo')&&!find('So dove abiti'));
   await tap(t.profile);
   await tap(t.closed);
   // Di chi non aveva una chat aperta si vede solo l'avatar, e di nessuno il motivo.
   const both=async(words,suffix)=>{
    await until('due conversazioni',()=>!!find(blocker.name)&&!!find(words.avatar_1)&&!!find(words.closed_info));
    screenshot('chiuse-'+suffix);
    await tap(words.report);
    await tap(words.report_harassment);
    await until('conferma',()=>!!find(words.report_confirm));
    screenshot('chiuse-conferma-'+suffix);
   };
   const sent=async(words,suffix,left)=>{
    await tap('button1');
    await until('voce tolta',()=>nodes().filter(n=>n.text.toLowerCase()===words.report.toLowerCase()).length===left);
    screenshot('chiuse-inviata-'+suffix);
   };
   try{
    language('it');
    await both(it,'it');
    await tap('button2');
    language('en');
    await both(t,'en');
    await sent(t,'en',1);
    language('it');
    await until('una conversazione',()=>!!find(it.closed_info));
    await tap(it.report);
    await tap(it.report_harassment);
    await until('conferma',()=>!!find(it.report_confirm));
    await sent(it,'it',0);
    await until('nessuna conversazione',()=>!!find(it.closed_none));
   }finally{language()}
   await until('di nuovo in inglese',()=>!!find(t.closed_none));
   // Chi gestisce il server legge entrambe le minacce. La prima segnalazione è quella di prima.
   const [two,three]=[2,3].map(n=>moderate('segnalazioni','mostra',n)),all=two+three;
   for(const text of ['Ti trovo','Smettila','So dove abiti'])assert.ok(all.includes(text),all);
   // Bloccato solo chi ha ancora un profilo.
   await tap(t.back);
   await tap(t.blocked);
   await until('un solo blocco',()=>nodes().filter(n=>n.text.toLowerCase()===t.unblock.toLowerCase()).length===1&&!!find(blocker.name));
   await tap(t.back);
   shell('input','keyevent','BACK');
   await until('ritorno a Intorno a te',()=>!!find(t.nearby));
   await blocker.send(null);
  });
  await step('cancellazione del profilo: solo dopo la conferma del server',async()=>{
   const erase=async()=>{
    await tap(t.delete);
    await until('conferma della cancellazione',()=>!!find(t.delete_title));
    await tap('button1');
   };
   await tap(t.profile);
   await unplug();
   await erase();
   await wait(5000);
   // Senza conferma non cambia nulla, né sul server né sul telefono.
   assert.equal((await friend.nearby()).data.chats.length,1);
   assert.ok(prefs().includes('name="adult"'));
   connect(bridge.url);
   await shows(one,60);
   await erase();
   await until('ritorno alla registrazione',()=>!!find(t.intro)&&!!find(t.adult));
   screenshot('cancellato');
   assert.ok(!prefs().includes('<string')&&!prefs().includes('<boolean'),prefs());
   assert.deepEqual(notices(),[]);
   assert.deepEqual(await live(),[]);
   assert.deepEqual((await friend.nearby()).data.chats,[]);
   // Il lettore continua a suonare: niente deve ricreare il profilo.
   player(two);player(one);
   await wait(20000);
   assert.deepEqual(await live(),[]);
   openApp();
   await until('ancora la registrazione',()=>!!find(t.intro));
   assert.ok(!prefs().includes('name="adult"'));
  });
  await step('nuova registrazione: chi aveva bloccato non la rivede, gli altri sì',async()=>{
   await tap(t.adult);
   await tap(t.name);
   shell('input','text','Nova');
   await tap(t.avatar_2);
   await tap('Deezer');
   await tap(t.enable);
   await shows(one);
   await until('Intorno a te',()=>!!find(t.nearby));
   assert.ok(!find(friend.name));
   const titles=async p=>{
    assert.equal(await p.send({title:'Intro',artist:'The xx'}),204);
    return (await p.nearby(north(20))).data.people.map(o=>o.title);
   };
   await until('visibile a chi non ha bloccato',async()=>(await titles(friend)).includes(one.title),40);
   // Vede chi le sta accanto, ma non chi ha bloccato.
   const seen=await titles(blocker);
   assert.ok(seen.includes('Intro')&&!seen.includes(one.title),String(seen));
   for(const p of [friend,blocker])await p.send(null);
  });
  await step('un profilo escluso si può cancellare, ma l’esclusione resta',async()=>{
   const id=1; // Lo stesso della prima registrazione: il blocco lo ha conservato.
   assert.match(moderate('escludi',id),/esclusa/);
   await until('spiegazione',()=>!!find(t.excluded),20);
   await tap(t.profile);
   await tap(t.delete);
   await until('conferma della cancellazione',()=>!!find(t.delete_title));
   await tap('button1');
   await until('ritorno alla registrazione',()=>!!find(t.intro));
   assert.match(moderate('esclusi'),/persona 1 .*senza profilo/);
   await tap(t.adult);
   await tap(t.name);
   shell('input','text','Terzo');
   await tap('Deezer');
   await tap(t.enable);
   await until('ancora esclusa',()=>!!find(t.excluded),20);
   assert.deepEqual(await live(),[]);
   moderate('riammetti',id);
   reopen();
   await until('riammessa',async()=>(await live()).length===1,30);
  });
  await step('permesso revocato',async()=>{
   shell('cmd','notification','disallow_listener',LISTENER);
   await shows(null);
  });
  console.log('Prova superata');
 }catch(error){
  if(error===ENOUGH){console.log('Prova breve superata');return}
  try{
   fs.writeFileSync('target/emulatore/richieste.log',bridge.seen.map(r=>JSON.stringify(r)).join('\n'));
   screenshot('errore');
   fs.writeFileSync('target/emulatore/errore.log',execFileSync(adbPath,['-s',serial,'logcat','-d','-t','2000'],{env,maxBuffer:1<<26}));
   console.error('Schermata e registro in target/emulatore');
  }catch{}
  throw error;
 }
}

build();
// A mano si può usare un server già avviato, per esempio insieme a simula.mjs.
const local='http://127.0.0.1:'+(process.env.VYBE_PORT||'4317');
// Senza credenziale risponde 401, con o senza la pagina web.
const ready=!auto&&await fetch(local+'/api/me/playback',{signal:AbortSignal.timeout(2500)}).then(r=>r.status===401,()=>false);
if(other&&!ready){
 console.error('Avvia prima node tests/emulatore.mjs, che tiene acceso il server.');
 process.exit(1);
}
// La prova automatica non tocca il database di chi la esegue.
const own=auto?await isolated('target/emulatore'):null;
const server=ready?{url:local,stop:async()=>{}}:await start('target/emulatore',auto?'0':new URL(local).port,own?.env);
const link=auto?await connectBridge(server.url):null;
let emulator;
try{
 console.log('Avvio dell’emulatore…');
 emulator=await startEmulator();
 install(link?.url??server.url);
 if(auto)await check(server,link);
 else{
  openApp();
  console.log(`Pagina: ${server.url}\nNell’emulatore: configura VYBE scegliendo Deezer, poi apri "Lettore finto".\nChiudi la finestra dell’emulatore o premi Ctrl+C per uscire.`);
  await Promise.race([emulator.closed,once(process,'SIGINT')]);
 }
}finally{
 await emulator?.stop();
 await link?.stop();
 await server.stop();
 own?.drop();
}

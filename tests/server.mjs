// Avvia il server per le prove. Quelle automatiche usano un database e una chiave propri,
// creati sul PostgreSQL di DATABASE_URL ed eliminati alla fine.
import {spawn,execFileSync} from 'node:child_process';
import {once} from 'node:events';
import {createInterface} from 'node:readline';
import fs from 'node:fs';
import path from 'node:path';

const exe=process.platform==='win32'?'.exe':'';

export function build(dir,...options){
 execFileSync('cargo',['build','--locked','--bin','vybe','--example','database','--target-dir',dir,...options],{stdio:'inherit'});
}

export async function isolated(dir){
 const tool=(...args)=>execFileSync(dir+'/debug/examples/database'+exe,args,{encoding:'utf8',stdio:['ignore','pipe','inherit']}).trim();
 const name=tool('crea'),url=new URL(process.env.DATABASE_URL);
 url.pathname='/'+name;
 const secret=fs.mkdtempSync(dir+'/chiave-');
 const env={DATABASE_URL:url.href,VYBE_KEY_FILE:path.resolve(secret,'chiave')};
 execFileSync(dir+'/debug/vybe'+exe,['chiave','nuova'],{env:{...process.env,...env},stdio:['ignore','ignore','inherit']});
 return {env,drop(){
  tool('elimina',name);
  fs.rmSync(secret,{recursive:true,force:true});
 }};
}

// Un comando di chi gestisce il server, dato mentre è acceso. Restituisce quello che scrive.
export const command=(dir,env,...args)=>execFileSync(dir+'/debug/vybe'+exe,args.map(String),
 {env:{...process.env,...env},encoding:'utf8',stdio:['ignore','pipe','pipe']});

// Con la pagina web, che serve a quasi tutte le prove. In lines, quello che compare nel terminale.
export async function start(dir,port,env={},kind='debug'){
 const server=spawn(`${dir}/${kind}/vybe${exe}`,[],
  {env:{...process.env,VYBE_DEMO:'1',...env,VYBE_PORT:port},windowsHide:true,stdio:['ignore','pipe','inherit']});
 const stopped=once(server,'exit'),lines=[];
 const output=createInterface({input:server.stdout}).on('line',line=>lines.push(line));
 const [line]=await Promise.race([once(output,'line'),stopped]);
 const url=String(line).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
 if(!url)throw Error('Il server non si è avviato: vedi il messaggio qui sopra');
 return {url,lines,stop:async()=>{if(server.exitCode===null&&!server.signalCode)server.kill();await stopped}};
}

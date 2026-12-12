import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {stripTypeScriptTypes} from 'node:module';
import vm from 'node:vm';
import {setImmediate as tick} from 'node:timers/promises';

test('TWA bridge checks origin, session and command id before toggling audio',async()=>{
 const src=await readFile(new URL('../web/lib/android-call.ts',import.meta.url),'utf8');
 const window=new EventTarget(),origin='https://orbita-chat.duckdns.org';
 const connect=Function('window','location',stripTypeScriptTypes(src).replaceAll('export function','function')+';return connectAndroidCall')(window,{origin});
 let n=0;
 const call={session:'now',muted:false,deaf:false,mute(){n++;this.muted=!this.muted},deafen(){this.deaf=!this.deaf}};
 const stop=connect(()=>call);
 const replies=[];
 const port={start(){},close(){},postMessage(m){replies.push(JSON.parse(m))}};
 const init=url=>window.dispatchEvent(Object.assign(new Event('message'),{data:'orbita-call-bridge-v1',origin:url,ports:[port]}));
 init('https://accounts.google.com');assert.equal(replies.length,0);
 init(origin);assert.equal(replies[0].session,'now');
 const command=(session,muted)=>port.onmessage({data:JSON.stringify({type:'call-command',id:'1',session,action:'both',muted,deaf:true})});
 command('old',true);await tick();assert.equal(n,0);
 command('now',true);command('now',false);await tick();
 assert.equal(n,1);assert.equal(call.deaf,true);assert.equal(replies.at(-1).ack,'1');
 stop();
});

test('push worker shows inbox event, acknowledges it and opens only local routes',async()=>{
 const src=await readFile(new URL('../web/public/notification-worker.js',import.meta.url),'utf8');
 const events={},shown=[],opened=[],requests=[],origin='https://orbita-chat.duckdns.org';
 const context=vm.createContext({URL,URLSearchParams,AbortSignal,setTimeout,clearTimeout,
  self:{location:{origin},addEventListener:(k,fn)=>events[k]=fn,registration:{showNotification:(title,opt)=>shown.push(opt)}},
  clients:{matchAll:async()=>[],openWindow:url=>opened.push(url)},
  fetch:async(path,options)=>{requests.push([path,options]);return {ok:true,json:async()=>({items:[{id:7,title:'Звонок',url:'/?room=abc&view=call'}],cursor:7})}}});
 vm.runInContext(src+';storage=async()=>({token:"demo"})',context);
 let done;const waitUntil=p=>done=p;
 events.push({waitUntil});await done;
 assert.equal(shown.length,1);assert.equal(requests[0][1].headers.Authorization,'Bearer demo');
 assert.equal(requests[1][0],'/api/push/ack');assert.equal(JSON.parse(requests[1][1].body).cursor,7);
 const click=async data=>{events.notificationclick({notification:{close(){},data},waitUntil});await done};
 await click(shown[0].data);await click({url:'https://example.org/'});await click({url:'/api/auth/google'});
 assert.deepEqual(opened,[origin+'/?room=abc&view=call']);
});

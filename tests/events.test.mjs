import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {stripTypeScriptTypes} from 'node:module';
import {setTimeout as delay} from 'node:timers/promises';

test('WebSocket client waits for acknowledgement, filters room hints, recovers on reconnect and returns to HTTP',async()=>{
 globalThis.window=new EventTarget();
 globalThis.location=new URL('https://localhost/');
 let socket;
 globalThis.WebSocket=class{
  static OPEN=1;
  readyState=1;
  bufferedAmount=0;
  constructor(url){this.url=url;socket=this}
  send(data){this.sent=JSON.parse(data)}
  close(){this.onclose?.()}
 };
 const source=await readFile(new URL('../web/lib/events.ts',import.meta.url),'utf8');
 const {signal,startEvents,watchEvents,liveDelay}=await import('data:text/javascript;base64,'+Buffer.from(stripTypeScriptTypes(source,{mode:'transform'})).toString('base64'));
 assert.equal(signal({}),undefined);
 let updates=0;
 const remove=watchEvents(['messages'],'room-a',()=>updates++);
 const stop=startEvents();
 try{
  assert.equal(socket.url.protocol,'wss:');socket.onopen();await delay(160);
  assert.equal(updates,1);
  socket.onmessage({data:JSON.stringify({event:'messages',room:'room-b'})});await delay(160);
  assert.equal(updates,1);
  for(let i=0;i<4;i++)socket.onmessage({data:JSON.stringify({event:'messages',room:'room-a'})});
  await delay(160);assert.equal(updates,2);
  const sent=signal({session:'local-test'});assert.equal(socket.sent.action,'voice/signal');
  socket.onmessage({data:JSON.stringify({seq:socket.sent.seq,ok:true})});await sent;
  assert.ok(liveDelay(2500)>2500);
  const interrupted=signal({session:'local-test'});
  socket.onclose();await assert.rejects(interrupted);
  assert.equal(signal({}),undefined);assert.equal(liveDelay(2500),2500);
 }finally{remove();stop()}
});

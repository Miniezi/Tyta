self.addEventListener('install',()=>self.skipWaiting());
self.addEventListener('activate',event=>event.waitUntil(clients.claim()));
function storage(){return new Promise((resolve,reject)=>{const open=indexedDB.open('orbita-push',1);open.onupgradeneeded=()=>open.result.createObjectStore('settings');open.onerror=()=>reject(open.error);open.onsuccess=()=>{const db=open.result,tx=db.transaction('settings'),read=tx.objectStore('settings').get('device');read.onsuccess=()=>resolve(read.result);read.onerror=()=>reject(read.error);tx.oncomplete=()=>db.close()}})}
let delivering=Promise.resolve();
async function visibleRooms(){
 const windows=await clients.matchAll({type:'window',includeUncontrolled:true});
 const rooms=await Promise.all(windows.filter(w=>w.visibilityState==='visible'&&w.focused).map(w=>new Promise(resolve=>{
  const channel=new MessageChannel(),timer=setTimeout(()=>{channel.port1.close();resolve('')},500);
  channel.port1.onmessage=e=>{clearTimeout(timer);channel.port1.close();resolve({room:typeof e.data?.room==='string'?e.data.room:'',ready:e.data?.ready===true})};
  try{w.postMessage({type:'orbita-visible-room'},[channel.port2])}catch{clearTimeout(timer);channel.port1.close();resolve('')}
 })));
 return {rooms:rooms.filter(Boolean).map(r=>r.room).filter(Boolean).slice(0,10),foreground:rooms.some(r=>r&&r.ready)};
}
async function inbox(token){
 const query=new URLSearchParams(),visible=await visibleRooms();for(const room of visible.rooms)query.append('visibleRoom',room);if(visible.foreground)query.set('foreground','1');
 const path='/api/push/inbox'+(query.size?'?'+query:'');
 for(let attempt=0;attempt<2;attempt++)try{const r=await fetch(path,{headers:{Authorization:'Bearer '+token},cache:'no-store',credentials:'omit',signal:AbortSignal.timeout(6000)});if(r.status===401)return null;if(!r.ok)throw new Error('unavailable');return await r.json()}catch(e){if(attempt===1)throw e}
}
self.addEventListener('push',event=>{
 delivering=delivering.catch(()=>{}).then(async()=>{
  const device=await storage();if(!device)return;
  let data;try{data=await inbox(device.token);if(!data)return}
  catch{await self.registration.showNotification('Орбита',{body:'Есть новое событие. Откройте приложение, когда появится связь.',tag:'orbita-offline',icon:'/icon-192.png',data:{url:'/'}});return}
  if(data.test)await self.registration.showNotification('Орбита · проверка',{body:'Push-уведомления на этом устройстве работают.',tag:'orbita-test-'+data.test,icon:'/icon-192.png',data:{url:'/'}});
  for(const item of data.items)await self.registration.showNotification(item.title,{body:item.body,tag:'orbita-'+item.id,icon:'/icon-192.png',silent:item.silent,data:{url:item.url}});
  if(data.remaining>0)await self.registration.showNotification('Орбита',{body:'Ещё '+data.remaining+' событий. Откройте список уведомлений.',tag:'orbita-summary',icon:'/icon-192.png',silent:true,data:{url:'/?view=alerts'}});
  for(let attempt=0;attempt<2;attempt++)try{const r=await fetch('/api/push/ack',{method:'POST',headers:{'Content-Type':'application/json',Authorization:'Bearer '+device.token},credentials:'omit',signal:AbortSignal.timeout(6000),body:JSON.stringify({cursor:data.cursor,test:data.test})});if(!r.ok)throw new Error('ack_failed');break}catch(e){if(attempt===1)throw e}
 });event.waitUntil(delivering);
});
function handoff(w,target){return new Promise(resolve=>{const channel=new MessageChannel(),timer=setTimeout(()=>{channel.port1.close();resolve(false)},2000);channel.port1.onmessage=e=>{if(e.data?.ok){clearTimeout(timer);channel.port1.close();resolve(true)}};w.postMessage({type:'orbita-open-room',room:target.searchParams.get('room'),view:target.searchParams.get('view')},[channel.port2])})}
self.addEventListener('notificationclick',event=>{event.notification.close();const target=new URL(event.notification.data?.url||'/',self.location.origin);if(target.origin!==self.location.origin||target.pathname!=="/"||target.username||target.password)return;event.waitUntil(clients.matchAll({type:'window',includeUncontrolled:true}).then(async windows=>{const w=windows.find(w=>new URL(w.url).origin===target.origin);if(w){await w.focus().catch(()=>{});if(await handoff(w,target))return;return clients.openWindow(target.href)}return clients.openWindow(target.href)}))});

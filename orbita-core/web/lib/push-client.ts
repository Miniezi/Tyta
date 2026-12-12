import {api} from './api';
let active=false,generation=0;
export const pushActive=()=>active;
export const resetPushState=()=>{active=false;generation++};
export async function deviceStorage(value?:any):Promise<any>{return new Promise((resolve,reject)=>{const open=indexedDB.open('orbita-push',1);open.onupgradeneeded=()=>open.result.createObjectStore('settings');open.onerror=()=>reject(open.error);open.onsuccess=()=>{const db=open.result,tx=db.transaction('settings',value===undefined?'readonly':'readwrite'),store=tx.objectStore('settings'),request=value===undefined?store.get('device'):value===null?store.delete('device'):store.put(value,'device');let result:any;request.onsuccess=()=>result=request.result;tx.oncomplete=()=>{db.close();resolve(result)};tx.onerror=()=>{db.close();reject(tx.error)}}})}
export function pushSupported(){return typeof window!=='undefined'&&'serviceWorker'in navigator&&'PushManager'in window&&'Notification'in window}
export async function pushStatus(){const ticket=generation;active=false;if(!pushSupported()||Notification.permission!=='granted')return false;const data=await deviceStorage();if(!data)return false;const reg=await navigator.serviceWorker.register('/notification-worker.js',{updateViaCache:'none'}),sub=await reg.pushManager.getSubscription();if(!sub||sub.endpoint!==data.endpoint)return false;const result=await api('push/status',{endpoint:sub.endpoint,token:data.token,restore:true});if(ticket!==generation)return false;active=!!result.active;return active}
export async function enablePush(){
 if(!pushSupported())throw new Error('Push недоступен в этом браузере. На Android откройте сайт в Chrome; на iPhone добавьте сайт на экран «Домой» и откройте оттуда. В тестовом APK используйте сайт в браузере.');
 // Permission request must start directly inside the click gesture (especially Safari).
 const permission=await Notification.requestPermission();if(permission!=='granted')throw new Error('Разрешите уведомления для сайта в настройках браузера.');
 const c=await api('push/config');if(!c.enabled)throw new Error('Web Push для браузера отключён. В приложении откройте «Настройки Android».');
 active=false;await navigator.serviceWorker.register('/notification-worker.js',{updateViaCache:'none'});const reg=await workerReady();
 const bytes=Uint8Array.from(atob(c.publicKey.replace(/-/g,'+').replace(/_/g,'/')),ch=>ch.charCodeAt(0));let sub=await reg.pushManager.getSubscription();
 if(sub?.options.applicationServerKey){const old=new Uint8Array(sub.options.applicationServerKey);if(old.length!==bytes.length||old.some((b,i)=>b!==bytes[i])){await api('push/unsubscribe',{endpoint:sub.endpoint});await sub.unsubscribe();sub=null}}
 sub??=await reg.pushManager.subscribe({userVisibleOnly:true,applicationServerKey:bytes});
 const result=await api('push/subscribe',{endpoint:sub.endpoint});try{await deviceStorage({...result,endpoint:sub.endpoint});active=true}catch(e){await api('push/unsubscribe',{endpoint:sub.endpoint});throw e}
}
export async function disablePush(){const reg=await navigator.serviceWorker.getRegistration('/'),sub=await reg?.pushManager.getSubscription(),data=await deviceStorage();if(sub||data)await api('push/unsubscribe',{endpoint:sub?.endpoint||data.endpoint});await sub?.unsubscribe();await deviceStorage(null);active=false}
export async function testPush(){const data=await deviceStorage();if(!data)throw new Error('Сначала подключите это устройство');return api('push/test',{endpoint:data.endpoint})}
export async function deliveryStatus(){const data=await deviceStorage();if(!data)throw new Error('Устройство не подключено');return api('push/status',{endpoint:data.endpoint,token:data.token})}
async function workerReady():Promise<ServiceWorkerRegistration>{let timer:ReturnType<typeof setTimeout>;try{return await Promise.race([navigator.serviceWorker.ready,new Promise<never>((_,reject)=>{timer=setTimeout(()=>reject(new Error('Не удалось запустить службу уведомлений. Обновите страницу и повторите.')),15000)})])}finally{clearTimeout(timer!)}}

export async function reconnectPush(){await disablePush();await enablePush()}

export async function connectedDevices(){const data=await deviceStorage();return api('push/status',{endpoint:data?.endpoint||'',...(data?.token?{token:data.token}:{})})}

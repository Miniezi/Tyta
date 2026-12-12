'use client';
import {useEffect,useRef,useState} from 'react';
import {Button} from '@/components/ui/button';
import {pushStatus,enablePush,disablePush,testPush,pushSupported,reconnectPush,deliveryStatus,connectedDevices} from '@/lib/push-client';
import {toast} from 'sonner';
export default function PushSettings({onEnabled}:{onEnabled:()=>void}){
 const [enabled,setEnabled]=useState(false),[loading,setLoading]=useState(true),[supported,setSupported]=useState(true),[deliveryError,setDeliveryError]=useState(''),[result,setResult]=useState(''),[permission,setPermission]=useState('default');
 const [deviceInfo,setDeviceInfo]=useState<any>(null);
 async function refreshDevices(){try{const info=await connectedDevices();if(alive.current)setDeviceInfo(info)}catch{}}
 const alive=useRef(true);
 useEffect(()=>{alive.current=true;setSupported(pushSupported());void refreshDevices();if('Notification'in window)setPermission(Notification.permission);void pushStatus().then(v=>{if(alive.current)setEnabled(v)}).catch(()=>{if(alive.current)setDeliveryError('Не удалось проверить подписку. Проверьте соединение и повторите.')}).finally(()=>{if(alive.current)setLoading(false)});return()=>{alive.current=false}},[]);
 async function change(reconnect=false){setLoading(true);setDeliveryError('');setResult('');try{if(enabled&&!reconnect){await disablePush();if(alive.current)setEnabled(false)}else{await(reconnect?reconnectPush():enablePush());if(alive.current){onEnabled();setEnabled(true);toast.success('Это устройство подключено к push')}}}catch(e:any){if(alive.current){setDeliveryError(e.message);toast.error(e.message)}}finally{if(alive.current){setLoading(false);void refreshDevices();if('Notification'in window)setPermission(Notification.permission)}}}
 async function test(){setLoading(true);setDeliveryError('');setResult('Отправляем тест…');try{
  const sent=await testPush();if(!alive.current)return;setResult('Запрос поставлен в очередь. Ожидаем подтверждение устройства…');
  for(let i=0;i<15;i++){await new Promise(resolve=>setTimeout(resolve,2000));if(!alive.current)return;const status=await deliveryStatus();if(!alive.current)return;if(!status.active){setEnabled(false);throw new Error('Подписка отключена. Подключите устройство заново.')}if(status.lastTestAck===sent.test){setResult('Получено устройством. Уведомление передано системе для отображения.');return}}
  setResult('За 30 секунд подтверждение не пришло. Доставка может задержаться: проверьте уведомления браузера в настройках ОС и ограничения фоновой работы.');
 }catch(e:any){if(alive.current){setResult('');setDeliveryError(e.message)}}finally{if(alive.current)setLoading(false)}}
 if(navigator.userAgent.includes('OrbitaEmbedded/2'))return <div className="microphone-test">
  <h4>На этом телефоне</h4>
  <p className="settings-note">Подключите Android Push для сообщений и входящих звонков в фоне.</p>
  <Button type="button" onClick={()=>location.assign('orbita-settings://launch')}>Настройки Android</Button>
 </div>;
 return <div className="microphone-test"><h4>Push на этом устройстве</h4><p className="settings-note muted">{enabled?'Устройство подключено: сообщения, упоминания и заявки в друзья доступны через Web Push.':'Включите отдельно на каждом телефоне или компьютере.'}</p>
 {deviceInfo&&<div className="settings-note"><strong>Устройств аккаунта: {deviceInfo.devices.length} / 10</strong><p>Подключите телефон и компьютер отдельно — оба будут получать уведомления. Отключение здесь затрагивает только это устройство.</p>{!deviceInfo.accountEnabled&&<p role="alert">Уведомления аккаунта выключены. Включите общий переключатель ниже.</p>}{deviceInfo.dnd&&<p role="alert">Включён режим «Не беспокоить»: обычные уведомления не отправляются.</p>}{deviceInfo.devices.map((d:any,i:number)=><p key={d.id}>{d.current?'Это устройство':'Устройство '+(i+1)} · {d.lastAck?'Последнее подтверждение: '+new Date(d.lastAck).toLocaleString():'Подтверждений доставки пока нет'}</p>)}</div>}
 <p className="settings-note">Разрешение браузера: {permission==='granted'?'выдано':permission==='denied'?'заблокировано — измените в настройках сайта':'ещё не запрошено'}.</p>
 <div className="diagnostic-actions"><Button type="button" variant={enabled?'outline':'secondary'} disabled={loading||!supported} onClick={()=>void change()}>{loading?'Подождите…':enabled?'Отключить на этом устройстве':'Включить на этом устройстве'}</Button>{enabled&&<Button type="button" variant="outline" disabled={loading} onClick={()=>void test()}>Проверить доставку</Button>}{supported&&<Button type="button" variant="outline" disabled={loading} onClick={()=>void change(true)}>Переподключить устройство</Button>}</div>
 {result&&<p className="settings-note" role="status" aria-live="polite">{result}</p>}{deliveryError&&<p role="alert" className="settings-note">{deliveryError}</p>}
 {!supported&&<p className="settings-note muted">В этом браузере или APK нет Web Push. Откройте Орбиту в поддерживающем push браузере. Нативному Android-клиенту нужен собственный обработчик уведомлений.</p>}
 <details className="settings-note"><summary>Настройка Android и ПК</summary><p><strong>Android:</strong> откройте сайт в Chrome, разрешите уведомления. Через меню браузера можно установить Орбиту на главный экран. Проверьте разрешение уведомлений для браузера в настройках Android. Принудительная остановка браузера и ограничения фоновой работы могут задерживать доставку.</p><p><strong>ПК:</strong> разрешите уведомления сайта и браузера в настройках системы. Проверьте режим «Не беспокоить». Вкладку можно закрыть; при полном завершении браузера доставка зависит от его фоновой работы.</p><p><strong>iPhone:</strong> добавьте сайт на экран «Домой» и включайте push из установленного приложения.</p></details>
 <p className="settings-note muted">Для обычных событий действуют настройки ниже и «Не беспокоить». Тест отправляется только по кнопке. Выход из аккаунта отключает его подписки в этом сеансе. Уведомления требуют подключения к интернету, сайту и push-службе. Громкость фонового уведомления управляется системой.</p></div>
}

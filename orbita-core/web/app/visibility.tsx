import {useEffect,useState} from 'react';
import {api} from '@/lib/api';

const labels = {
 enabled:'Режим невидимости', online:'Скрывать статус онлайн', lastSeen:'Скрывать последнюю активность',
 typing:'Скрывать набор сообщения', reads:'Скрывать прочтение', active:'Скрывать в списке активных',
 entry:'Отключить уведомления о входе в текстовый канал'
};
export function Visibility(){
 const [settings,setSettings]=useState<any>(),[calls,setCalls]=useState<any[]>([]),[error,setError]=useState(''),[busy,setBusy]=useState(false);
 useEffect(()=>{
  let alive=true;
  api('admin/settings',{}).then(s=>{if(alive)setSettings(s)}).catch(e=>{if(alive)setError(e.message)});
  let timer:ReturnType<typeof setTimeout>;
  async function poll(){
   try{const d=await api('admin/monitor',{});if(alive)setCalls(d.calls)}
   catch(e:any){if(alive)setError(e.message)}
   if(alive)timer=setTimeout(poll,8000);
  }
  void poll();return()=>{alive=false;clearTimeout(timer)};
 },[]);
 async function update(route:string,body:object){
  setBusy(true);setError('');
  try{const d=await api(route,body);if(route==='admin/disconnect')setCalls((await api('admin/monitor',{})).calls);else setSettings(d)}
  catch(e:any){setError(e.message)}finally{setBusy(false)}
 }
 return <section className="admin-explainer"><div><h2>Режим невидимости</h2>
 {error&&<p role="alert">{error}</p>}
 {settings&&<>{settings.allowed?<>{Object.entries(labels).map(([key,label])=><label className="setting-switch" key={key}><span>{label}</span><input type="checkbox" disabled={busy} checked={settings[key]} onChange={e=>void update('admin/visibility',{key,value:e.target.checked})}/></label>)}
 {settings.enabled&&<button disabled={busy} onClick={()=>void update('admin/visibility',{key:'enabled',value:false})}>◉ Невидимка · выйти</button>}</>:<p>Доступ к режиму предоставляет владелец.</p>}
 {settings.admins?.map((a:any)=><label className="setting-switch" key={a.id}>Разрешить режим · {a.name}<input disabled={busy} type="checkbox" checked={!!a.allowed} onChange={e=>void update('admin/grant',{user:a.id,allowed:e.target.checked})}/></label>)}</>}
 <p>Закрытые каналы доступны участникам сообщества. Личные переписки доступны их участникам. Модерация сообщений требует роли владельца или администратора сообщества.</p>
 <h3>Состояние голосовых каналов</h3>
 {calls.length===0&&<p>Нет активных подключений в доступных голосовых каналах.</p>}
 {calls.map(c=><div key={c.session}><strong>{c.roomName} · {c.name}</strong>
 {c.metrics && JSON.parse(c.metrics).map((m:any,i:number)=><p key={i}>Соединение {i+1} · {m.state==='connected'?'подключено':m.state==='connecting'?'подключение':'нет соединения'} · RTT {m.rtt==null?'—':Math.round(m.rtt)+' мс'} · потери {m.loss==null?'—':m.loss+'%'}</p>)}
 {(!c.metrics||c.metrics==='[]')&&<span> · нет измерений </span>}
 {!!c.canKick&&<button disabled={busy} onClick={()=>void update('admin/disconnect',{room:c.room,user:c.user,session:c.session})}>Отключить участника</button>}</div>)}
 </div></section>
}

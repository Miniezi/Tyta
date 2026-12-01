import {useEffect,useState} from 'react';
import {Button} from '@/components/ui/button';
import {api} from '@/lib/api';
export function GoogleStart(){
 const [busy,setBusy]=useState(false);
 useEffect(()=>{const reset=()=>setBusy(false);window.addEventListener('pageshow',reset);return()=>window.removeEventListener('pageshow',reset)},[]);
 return <Button className="full" size="lg" variant="outline" disabled={busy} onClick={()=>{setBusy(true);location.assign('/api/auth/google')}}>{busy?'Переходим в Google…':'Войти через Google'}</Button>
}
export function ChooseLogin({done}:{done:()=>Promise<void>}){
 const [login,setLogin]=useState(''),[busy,setBusy]=useState(false),[error,setError]=useState('');
 return <main className="auth-page"><form className="auth-form" onSubmit={async e=>{e.preventDefault();setBusy(true);try{await api('auth/google/login',{login});await done()}catch(e:any){setError(e.message)}finally{setBusy(false)}}}><h1>Выберите логин в Орбите</h1><label>Логин<input required autoFocus autoComplete="username" value={login} pattern="[a-z0-9_]{3,24}" onChange={e=>setLogin(e.target.value)}/></label><small>3–24 латинские буквы, цифры или подчёркивания</small>{error&&<p role="alert">{error}</p>}<Button disabled={busy}>Сохранить</Button></form></main>
}
export function GoogleAccount({me,enabled,done}:{me:any,enabled:boolean,done:()=>Promise<void>}){
 const [password,setPassword]=useState(''),[error,setError]=useState(''),[busy,setBusy]=useState(false);
 if(!enabled&&!me.google)return null;
 const action=me.google?(me.hasPassword?'unlink':'password'):'link';
 async function apply(){setBusy(true);setError('');try{const d=await api('auth/google/'+action,{password});setPassword('');if(action==='link'){location.assign(d.url);return}await done()}catch(e:any){setError(e.message)}finally{setBusy(false)}}
 return <section><strong>{me.google?'Google подключён':'Вход через Google'}</strong><label className="field">{action==='password'?'Новый пароль · минимум 12 символов':'Подтвердите пароль Орбиты'}<input type="password" autoComplete={action==='password'?'new-password':'current-password'} value={password} onChange={e=>setPassword(e.target.value)}/></label>{action==='password'&&<small>Для установки пароля войдите через Google в последние пять минут.</small>}<Button type="button" variant="outline" disabled={busy||!password} onClick={()=>void apply()}>{busy?'Подождите…':action==='link'?'Привязать Google':action==='unlink'?'Отвязать Google':'Установить пароль'}</Button>{error&&<p role="alert">{error}</p>}</section>
}

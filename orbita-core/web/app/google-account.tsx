import {Terms} from './terms';
import {useEffect,useState} from 'react';
import {Button} from '@/components/ui/button';
import {api} from '@/lib/api';
export function GoogleStart(){
 const [busy,setBusy]=useState(false),[pending,setPending]=useState(()=>sessionStorage.getItem('orbita-google-pending')==='1'),[error,setError]=useState('');
 useEffect(()=>{const reset=()=>{setBusy(false);setPending(sessionStorage.getItem('orbita-google-pending')==='1')};window.addEventListener('pageshow',reset);window.addEventListener('focus',reset);document.addEventListener('visibilitychange',reset);return()=>{window.removeEventListener('pageshow',reset);window.removeEventListener('focus',reset);document.removeEventListener('visibilitychange',reset)}},[]);
 async function cancel(){setBusy(true);setError('');try{await api('auth/google/cancel',{});sessionStorage.removeItem('orbita-google-pending');setPending(false)}catch(e:any){setError(e.message)}finally{setBusy(false)}}
 return <div className="google-start"><Button type="button" className="full" size="lg" variant="outline" disabled={busy} onClick={()=>{sessionStorage.setItem('orbita-google-pending','1');setPending(true);setBusy(true);location.assign('/api/auth/google')}}>{busy?'Подождите…':'Войти через Google'}</Button>{pending&&<Button type="button" className="full" variant="ghost" disabled={busy} onClick={()=>void cancel()}>Отменить вход через Google</Button>}{error&&<p role="alert" className="google-error">{error}</p>}</div>
}
export function ChooseLogin({done}:{done:()=>Promise<void>}){
 const [login,setLogin]=useState(''),[busy,setBusy]=useState(false),[error,setError]=useState('');
 async function cancel(){setBusy(true);setError('');try{await api('auth/logout',{});sessionStorage.removeItem('orbita-google-pending');await done()}catch(e:any){setError(e.message)}finally{setBusy(false)}}
 return <main className="auth-page google-login-page"><div className="auth-form-wrap"><form className="auth-form google-login-form" onSubmit={async e=>{e.preventDefault();setBusy(true);setError('');try{await api('auth/google/login',{login,terms:new FormData(e.currentTarget).get('terms')});sessionStorage.removeItem('orbita-google-pending');await done()}catch(e:any){setError(e.message)}finally{setBusy(false)}}}><h2>Выберите логин в Орбите</h2><p className="muted">Google подтвердил ваш аккаунт. Осталось выбрать имя для входа.</p><label className="field">Логин<input required autoFocus autoComplete="username" autoCapitalize="none" spellCheck={false} value={login} maxLength={24} pattern="[a-z0-9_]{3,24}" disabled={busy} onChange={e=>setLogin(e.target.value.toLowerCase())}/></label><small className="muted">3–24 латинские буквы, цифры или подчёркивания</small><Terms accept/>{error&&<p role="alert" className="google-error">{error}</p>}<Button type="submit" size="lg" className="full" disabled={busy}>Сохранить</Button><Button type="button" variant="outline" className="full" disabled={busy} onClick={()=>void cancel()}>Отмена · вернуться ко входу</Button></form></div></main>
}
export function GoogleAccount({me,enabled,done}:{me:any,enabled:boolean,done:()=>Promise<void>}){
 const [password,setPassword]=useState(''),[error,setError]=useState(''),[busy,setBusy]=useState(false);
 if(!enabled&&!me.google)return null;
 const action=me.google?(me.hasPassword?'unlink':'password'):'link';
 async function apply(){setBusy(true);setError('');try{const d=await api('auth/google/'+action,{password});setPassword('');if(action==='link'){location.assign(d.url);return}await done()}catch(e:any){setError(e.message)}finally{setBusy(false)}}
 return <section><strong>{me.google?'Google подключён':'Вход через Google'}</strong><label className="field">{action==='password'?'Новый пароль · минимум 12 символов':'Подтвердите пароль Орбиты'}<input type="password" autoComplete={action==='password'?'new-password':'current-password'} value={password} onChange={e=>setPassword(e.target.value)}/></label>{action==='password'&&<small>Для установки пароля войдите через Google в последние пять минут.</small>}<Button type="button" variant="outline" disabled={busy||!password} onClick={()=>void apply()}>{busy?'Подождите…':action==='link'?'Привязать Google':action==='unlink'?'Отвязать Google':'Установить пароль'}</Button>{error&&<p role="alert">{error}</p>}</section>
}

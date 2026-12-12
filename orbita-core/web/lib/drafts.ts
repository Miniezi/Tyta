const prefix=(user:string)=>'orbita.draft.'+encodeURIComponent(user)+'.';
const key=(user:string,room:string)=>prefix(user)+encodeURIComponent(room);
export function readDraft(user:string,room:string){
 try{return localStorage.getItem(key(user,room))||''}catch{return ''}
}
export function saveDraft(user:string,room:string,value:string){
 try{
  if(value)localStorage.setItem(key(user,room),value);
  else localStorage.removeItem(key(user,room));
 }catch{/* Private storage can be disabled. Keep the React state. */}
}
export function clearDrafts(user:string){
 try{for(const k of Object.keys(localStorage))if(k.startsWith(prefix(user)))localStorage.removeItem(k)}catch{}
}

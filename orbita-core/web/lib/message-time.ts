export function dayKey(value:number){const d=new Date(value);return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`}
export function dayLabel(value:number,now=new Date()){
 const date=new Date(value),yesterday=new Date(now);yesterday.setDate(yesterday.getDate()-1);
 if(dayKey(value)===dayKey(now.getTime()))return 'Сегодня';
 if(dayKey(value)===dayKey(yesterday.getTime()))return 'Вчера';
 return date.toLocaleDateString('ru',{day:'numeric',month:'long',...(date.getFullYear()!==now.getFullYear()?{year:'numeric'}:{})});
}
export function clockLabel(value:number){return new Date(value).toLocaleTimeString('ru',{hour:'2-digit',minute:'2-digit'})}

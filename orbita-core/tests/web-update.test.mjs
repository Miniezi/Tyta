import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {stripTypeScriptTypes} from 'node:module';

test('web update is deferred during calls and verifies HTML before reload', async()=>{
 const src=await readFile(new URL('../web/lib/web-update.ts',import.meta.url),'utf8');
 const code=stripTypeScriptTypes(src.replace("import {toast} from 'sonner';",'').replace('export function','function'));
 const doc=new EventTarget(),win=new EventTarget();
 let busy=true,click,reloads=0,html='stale';
 const toast=(_,opts)=>{click=opts.action.onClick};
 toast.dismiss=toast.error=()=>{};
 const watch=Function('toast','window','document','navigator','location','fetch','__ORBITA_BUILD__',code+';return watchBuild')(
  toast,win,doc,{onLine:true},{reload(){reloads++}},async()=>({ok:true,json:async()=>({build:'new'}),text:async()=>html}),'old');
 const stop=watch(()=>busy);
 try{
  const check=async()=>{win.dispatchEvent(new Event('online'));await new Promise(r=>setImmediate(r))};
  await check();assert.equal(click,undefined);
  busy=false;await check();await click();assert.equal(reloads,0);
  html='<meta content="new">';busy=true;await click();assert.equal(reloads,0);
  busy=false;await click();assert.equal(reloads,1);
 }finally{stop()}
});

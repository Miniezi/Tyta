import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {stripTypeScriptTypes} from 'node:module';
test('drafts stay scoped to the current account and room and clear on logout',async()=>{
 const code=stripTypeScriptTypes(await readFile(new URL('../web/lib/drafts.ts',import.meta.url),'utf8')).replaceAll('export function','function');
 const storage={getItem(k){return this[k]},setItem(k,v){this[k]=v},removeItem(k){delete this[k]}};
 const {saveDraft,readDraft,clearDrafts}=Function('localStorage',code+';return {saveDraft,readDraft,clearDrafts}')(storage);
 saveDraft('alice','1','one');saveDraft('bob','1','two');saveDraft('alice','2','three');
 assert.equal(readDraft('alice','1'),'one');assert.equal(readDraft('alice','2'),'three');
 clearDrafts('alice');assert.equal(readDraft('alice','1'),'');assert.equal(readDraft('bob','1'),'two');
});

import processor from '../vendor/rnnoise/processor.js?url';
import model from '../vendor/rnnoise/model.wasm?url';
let binary:Promise<ArrayBuffer>|undefined;
export async function openDenoiser(ctx:AudioContext){
 if(!ctx.audioWorklet||ctx.sampleRate!==48000)throw new Error('AudioWorklet 48 кГц недоступен');
 binary??=fetch(model).then(r=>{if(!r.ok)throw new Error('Модель недоступна');return r.arrayBuffer()}).catch(e=>{binary=undefined;throw e});
 const [wasmBinary]=await Promise.all([binary,ctx.audioWorklet.addModule(processor)]);
 const node=new AudioWorkletNode(ctx,'@sapphi-red/web-noise-suppressor/rnnoise',{processorOptions:{maxChannels:1,wasmBinary}});
 return Object.assign(node,{destroy:()=>node.port.postMessage('destroy')});
}

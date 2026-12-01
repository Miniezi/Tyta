import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
const dir=process.argv[2],assets=path.join(dir,'assets'),html=fs.readFileSync(path.join(dir,'index.html'),'utf8');
const files=fs.readdirSync(assets).filter(s=>/\.(js|css|wasm)$/.test(s)),visited=new Set();
function trace(name){if(!files.includes(name)||visited.has(name))return;visited.add(name);
 if(name.endsWith('.js'))for(const [,f] of fs.readFileSync(path.join(assets,name),'utf8').matchAll(/(?:\bfrom\s*|\bimport\s*)["'](?:\.\/|\/assets\/)([^"']+\.js)["']/g))trace(f)}
for(const [,name] of html.matchAll(/(?:src|href)=["']\/assets\/([^"']+)["']/g))trace(name);
const totals={};for(const kind of ['initialJs','initialCss','allAssets'])totals[kind]={bytes:0,gzip:0,brotli:0};
for(const name of files){const bytes=fs.readFileSync(path.join(assets,name)),gz=zlib.gzipSync(bytes,{level:9}),br=zlib.brotliCompressSync(bytes);
 for(const kind of ['allAssets',...(visited.has(name)?[name.endsWith('.js')?'initialJs':'initialCss']:[])]){totals[kind].bytes+=bytes.length;totals[kind].gzip+=gz.length;totals[kind].brotli+=br.length}
 if(process.argv.includes('--compress')){fs.writeFileSync(path.join(assets,name+'.gz'),gz);fs.writeFileSync(path.join(assets,name+'.br'),br)}}
console.log(JSON.stringify({initial:[...visited],totals},null,2));

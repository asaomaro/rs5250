/** Explicit original-only oracle. Normal Cargo/build/product never invokes this script. */
import {lstat,realpath,readFile,mkdir,writeFile} from 'node:fs/promises';
import {resolve,dirname,basename,join,relative,isAbsolute,sep} from 'node:path';
import {pathToFileURL} from 'node:url';
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {tagged,restore} from './values.mjs';
import {protocolCases,deviceCases,vocabularyCases,nvtStartupCases} from './pure-cases.mjs';
import {telnetCases,environmentWireCases} from './telnet-cases.mjs';
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const outside=(root,path)=>{const rel=relative(root,path);return isAbsolute(rel)||rel==='..'||rel.startsWith(`..${sep}`);};
const moduleNames={bytes:'protocol/bytes',gds:'protocol/gds',constants:'protocol/constants',aid:'session/aid-keys',terminal:'session/terminal-type',device:'telnet/device-name',nvt:'telnet/nvt-text',startup:'telnet/startup-record',startupCodes:'telnet/startup-codes',telnet:'telnet/telnet',telnetConstants:'telnet/constants'};

/** Expand/re-tag every tagged node to catch RLE loss or IEEE/UTF16 normalization before writing. */
function checkTags(value){
 if(value&&typeof value==='object'){
  if(['undefined','null','number','string','boolean','object','array'].includes(value.kind)){
   if(JSON.stringify(tagged(restore(value)))!==JSON.stringify(value))throw new Error('tag roundtrip');
   return;
  }
  for(const item of Object.values(value))checkTags(item);
 }
}

/** Independent matrix inventory rejects a silently shortened byte/option sampling loop. */
function checkCoverage(groups){
 for(const [name,group] of Object.entries(groups)){
  if(new Set(group.cases.map(entry=>entry.id)).size!==group.cases.length)throw new Error('duplicate case id '+name);
 }
 const ids=name=>new Set(groups[name].cases.map(entry=>entry.id));
 const protocol=ids('protocol'),telnet=ids('telnet'),nvt=ids('nvt_startup');
 for(let byte=0;byte<=255;byte++){
  for(const command of [251,252,253,254])if(!telnet.has(`option:${command}:${byte}`))throw new Error('option matrix incomplete');
  for(const id of [`command:${byte}`,`send-byte:${byte}`,`sb-command:${byte}`])if(!telnet.has(id))throw new Error('telnet byte matrix incomplete');
  for(const id of [`reader:u8:${byte}`,`writer:u8:${byte}`,`helpers:${byte}`,`gds:flag:${byte}`,`gds:header:${byte}`])if(!protocol.has(id))throw new Error('protocol byte matrix incomplete');
  for(const pos of [0,3,79,1919,-1,-81])if(!nvt.has(`nvt:${byte}:${pos}`))throw new Error('nvt byte matrix incomplete');
 }
}

/** Reject aliases and existing output; collect in memory before creating the new directory. */
async function main(){
 const [sourceArg,outputArg,...extra]=process.argv.slice(2);
 if(!sourceArg||!outputArg||extra.length||Number(process.versions.node.split('.')[0])!==26)throw new Error('usage/runtime');
 const root=await realpath(resolve(sourceArg));if(root!==resolve(sourceArg))throw new Error('source alias');
 const requested=resolve(outputArg),parent=await realpath(dirname(requested));if(parent!==dirname(requested))throw new Error('output ancestor alias');
 const output=join(parent,basename(requested));if(!outside(root,output))throw new Error('inside original');
 try{await lstat(output);throw new Error('exists');}catch(error){if(error.code!=='ENOENT')throw error;}
 // No application settings or secret environment reach any original pure module.
 for(const key of Object.keys(process.env))if(!['SYSTEMROOT','WINDIR'].includes(key.toUpperCase()))delete process.env[key];
 process.env.PATH=process.platform==='win32'?dirname(process.execPath):'/usr/bin:/bin';
 const git=(...args)=>execFileSync('git',['-C',root,...args],{encoding:'utf8',stdio:['ignore','pipe','pipe']});
 const source_commit=git('rev-parse','HEAD').trim();if(source_commit!=='c4b69ea4dd84aedf6a016b81a8656806d6867157')throw new Error('source commit');
 const selected=new Set(Object.values(moduleNames).map(name=>`packages/tn5250/src/${name}.ts`));selected.add('packages/tn5250/src/transport/types.ts');
 const tracked=git('ls-files','-z').split('\0');
 const originals=tracked.filter(path=>/^packages\/(base|ebcdic)\/src\/.*\.ts$/.test(path)||selected.has(path)).sort();
 if([...selected].some(path=>!originals.includes(path)))throw new Error('missing source');
 const paths=['package.json',...['base','ebcdic','tn5250'].map(name=>`packages/${name}/package.json`),...originals.flatMap(path=>[path,path.replace('/src/','/dist/').replace(/\.ts$/,'.js'),path.replace('/src/','/dist/').replace(/\.ts$/,'.d.ts')])].sort();
 const fingerprint=async()=>{const result={};for(const path of paths){const requested=join(root,path),actual=await realpath(requested);if(actual!==requested||outside(root,actual))throw new Error('source alias');result[path]=hash(await readFile(actual));}return result;};
 const sources=await fingerprint();
 const require=createRequire(join(root,'packages/tn5250/package.json'));
 for(const name of ['base','ebcdic'])if(await realpath(require.resolve(`@ts5250/${name}`))!==join(root,`packages/${name}/dist/index.js`))throw new Error('dependency alias');
 const load=path=>import(pathToFileURL(join(root,path)).href);
 const modules={};for(const [name,path]of Object.entries(moduleNames))modules[name]=await load(`packages/tn5250/dist/${path}.js`);
 modules.codec=await load('packages/ebcdic/dist/codec.js');
 const oldCrypto=Object.getOwnPropertyDescriptor(globalThis,'crypto');
 Object.defineProperty(globalThis,'crypto',{configurable:true,value:{getRandomValues(array){for(let i=0;i<array.length;i++)array[i]=(i*17+3)&255;return array;}}});
 let groups;
 try{groups={protocol:protocolCases(modules),device:deviceCases(modules),vocabulary:vocabularyCases(modules),nvt_startup:nvtStartupCases(modules),environment:await environmentWireCases(modules),telnet:await telnetCases(modules)};}
 finally{if(oldCrypto)Object.defineProperty(globalThis,'crypto',oldCrypto);else delete globalThis.crypto;}
 checkCoverage(groups);
 const correctionGroups=new Set(['option-duplex','sb-control','pre-neg-eor','close-auth','nvt-reentrant','gds-length','env-seed-prefix','utf16-wire','prototype','device-pattern','limits','nvt-geometry','auth-missing-seed']);
 for(const group of Object.values(groups))for(const entry of group.cases){
  if(!['original_replay','intentional_correction','js_observation'].includes(entry.scope)||entry.scope==='intentional_correction'&&!entry.correction_group)throw new Error('unclassified case');
  if(entry.correction_group!==undefined&&!correctionGroups.has(entry.correction_group))throw new Error('unknown correction group');
 }
 const fixture={schema_version:1,source_commit,oracle_runtime:{node:process.version,v8:process.versions.v8},sources,
  value_model:{strings:'raw UTF16 units',numbers:'big endian IEEE754 bits; explanatory finite value/special',arrays:'items or rle length/runs; fully restorable',optional:'own undefined tagged; absent object entry remains absent',typed_arrays:'explicit array projection; view identity only in js_observation',scope:'original_replay / intentional_correction (old outcome only) / js_observation',entropy:'synthetic getRandomValues[i]=(17*i+3)&255; device RNG explicit',async:'controlled Promise outcomes; two setImmediate turns per operation; per-case unhandled rejection capture'},
  references:Object.fromEntries(Object.entries(moduleNames).map(([name,path])=>[name,{source:`packages/tn5250/src/${path}.ts`,compiled:`packages/tn5250/dist/${path}.js`}])) ,...groups};
 checkTags(fixture);
 if(JSON.stringify(sources)!==JSON.stringify(await fingerprint())||git('rev-parse','HEAD').trim()!==source_commit)throw new Error('source changed');
 const serialized=JSON.stringify(fixture)+'\n';if(!serialized.isWellFormed()||serialized.includes(root)||serialized.includes(output))throw new Error('serialization');
 JSON.parse(serialized);
 await mkdir(output);await writeFile(join(output,'fixtures.json'),serialized,{flag:'wx'});
 process.stderr.write(JSON.stringify({event:'tn5250-wire-oracle',groups:Object.fromEntries(Object.entries(groups).map(([name,group])=>[name,group.cases.length])),bytes:Buffer.byteLength(serialized),sha256:hash(serialized),sources:paths.length})+'\n');
}
main().catch(()=>{process.stderr.write('TN5250 wire oracle failed (Node26, compiled source and new outside output directory required)\n');process.exitCode=1;});

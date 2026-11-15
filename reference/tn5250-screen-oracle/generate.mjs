/** Explicit screen-only oracle. Normal Cargo/build/product never invokes this CLI (screen T1). */
import {lstat,realpath,readFile,mkdir,writeFile} from 'node:fs/promises';
import {resolve,dirname,basename,join,relative,isAbsolute,sep} from 'node:path';
import {pathToFileURL} from 'node:url';
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {tagged,restore} from '../tn5250-wire-oracle/values.mjs';
import {collectCases} from './cases.mjs';

const SOURCE_COMMIT='c4b69ea4dd84aedf6a016b81a8656806d6867157';
const MODULES={attr:'attributes',sentinel:'attr-sentinel',search:'search',validation:'field-validate',columns:'column-separator'};
const GROUPS=['attributes','sentinels','positions','navigation','search','validation','columns'];
const SCOPES=new Set(['original_replay','intentional_correction','js_observation']);
const CORRECTIONS=new Set(['geometry-safety','snapshot-privacy','diagnostic-redaction','unicode-shift-class']);
const TAGS=new Set(['undefined','null','number','string','boolean','object','array']);
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const outside=(root,path)=>{const rel=relative(root,path);return isAbsolute(rel)||rel==='..'||rel.startsWith(`..${sep}`);};
const plain=value=>value!==null&&typeof value==='object'&&Object.getPrototypeOf(value)===Object.prototype;
const nonempty=value=>typeof value==='string'&&value.length>0;

/** JSON must not silently drop functions/undefined, repair nonfinite numbers, or invoke custom prototypes. */
function checkJson(value,ancestors=new Set()){
 if(value===null||typeof value==='string'||typeof value==='boolean')return;
 if(typeof value==='number'){if(!Number.isFinite(value)||Object.is(value,-0))throw new Error('nonstructural number');return;}
 if(!Array.isArray(value)&&!plain(value))throw new Error('non-JSON value');
 if(ancestors.has(value))throw new Error('cyclic value');
 ancestors.add(value);
 const keys=Reflect.ownKeys(value);
 for(const key of keys){
  if(typeof key!=='string')throw new Error('symbol key');
  if(Array.isArray(value)&&key==='length')continue;
  const descriptor=Object.getOwnPropertyDescriptor(value,key);
  if(!descriptor||!descriptor.enumerable||!Object.hasOwn(descriptor,'value'))throw new Error('nondata property');
  if(Array.isArray(value)&&(!/^(0|[1-9][0-9]*)$/.test(key)||Number(key)>=value.length))throw new Error('decorated array');
  checkJson(descriptor.value,ancestors);
 }
 if(Array.isArray(value)&&keys.length!==value.length+1)throw new Error('sparse array');
 ancestors.delete(value);
}

/** Reuse the wire value model exactly; restore/serializer defects must abort, never become source errors. */
function checkTag(value){
 if(!plain(value)||!TAGS.has(value.kind))throw new Error('missing tagged value');
 if(JSON.stringify(tagged(restore(value)))!==JSON.stringify(value))throw new Error('tag roundtrip');
}

/** Check nested tagged nodes without interpreting or changing the model dictionary. */
function checkTags(value){
 if(value!==null&&typeof value==='object'){
  if(plain(value)&&TAGS.has(value.kind)){checkTag(value);return;}
  for(const item of Object.values(value))checkTags(item);
 }
}

/** Keep source observations classified and named; no automatic fallback can hide an omitted correction. */
function checkCollection(collection){
 checkJson(collection);
 if(!plain(collection)||!plain(collection.models)||!plain(collection.groups))throw new Error('collection shape');
 if(Object.keys(collection).sort().join(',')!=='groups,models')throw new Error('collection keys');
 if(Object.keys(collection.groups).sort().join(',')!==[...GROUPS].sort().join(','))throw new Error('group inventory');
 if(Object.keys(collection.models).length===0)throw new Error('missing models');
 for(const [id,model]of Object.entries(collection.models)){if(!nonempty(id))throw new Error('model id');checkTag(model);}
 for(const name of GROUPS){
  const group=collection.groups[name];
  if(!plain(group)||!Array.isArray(group.cases)||group.cases.length===0)throw new Error('empty group');
  const ids=new Set();
  for(const entry of group.cases){
   if(!plain(entry)||!nonempty(entry.id)||ids.has(entry.id)||!nonempty(entry.operation)||!SCOPES.has(entry.scope))throw new Error('case identity/scope');
   ids.add(entry.id);
   if(entry.scope==='intentional_correction'&&!nonempty(entry.correction_group))throw new Error('unclassified correction');
   if(entry.correction_group!==undefined&&!CORRECTIONS.has(entry.correction_group))throw new Error('unknown correction group');
   checkTag(entry.args);
   const outcome=entry.outcome;
   if(plain(outcome)&&Object.keys(outcome).join(',')==='ok')checkTag(outcome.ok);
   else if(plain(outcome)&&Object.keys(outcome).join(',')==='error'){
    if(!plain(outcome.error)||!['code,message,name','candidates,code,message,name'].includes(Object.keys(outcome.error).sort().join(',')))throw new Error('error shape');
    for(const key of ['name','message']){
     const units=outcome.error[key];
     if(!Array.isArray(units)||units.some(unit=>!Number.isInteger(unit)||unit<0||unit>65535))throw new Error('error text');
    }
    checkTag(outcome.error.code);
    if(Object.hasOwn(outcome.error,'candidates'))checkTag(outcome.error.candidates);
   }else throw new Error('outcome shape');
  }
 }
 checkJson(collection);
 checkTags(collection);
}

/** Freeze matrix coverage independently of collection loops, so shortened sampling cannot replace the baseline. */
function checkCoverage(collection){
 const counts={attributes:265,sentinels:867,positions:125,navigation:23453,search:2158,validation:8659,columns:525};
 const indexes={};
 for(const name of GROUPS){
  const entries=collection.groups[name].cases;
  if(entries.length!==counts[name])throw new Error('case count changed');
  indexes[name]=new Map(entries.map(entry=>[entry.id,entry]));
 }
 /** IDs, operations, and relevant inputs must agree; preserving only an ID is not coverage. */
 const requireCase=(group,id,operation,accept)=>{
  const entry=indexes[group].get(id);
  if(!entry||entry.operation!==operation||!accept(restore(entry.args)))throw new Error('matrix incomplete');
 };
 for(let byte=0;byte<=255;byte++){
  requireCase('attributes',`byte:${byte}`,'decode_attribute',args=>args.byte===byte);
  requireCase('sentinels',`byte:${byte}`,'sentinel_byte',args=>args.byte===byte);
  requireCase('sentinels',`keep:${byte}`,'keep_markers',args=>args.index===byte);
  requireCase('sentinels',`strip:${byte}`,'strip_sentinels',args=>typeof args.value==='string');
 }
 for(let length=0;length<=8;length++)for(let mask=0;mask<2**length;mask++){
  requireCase('columns',`bits:${length}:${mask}`,'column_separator_runs',args=>
   Array.isArray(args.bits)&&args.bits.length===1&&Array.isArray(args.bits[0])&&args.bits[0].length===length&&
   args.bits[0].every((bit,index)=>bit===Boolean(mask&(1<<index))));
 }
 const navModels=[...Array.from({length:8},(_,index)=>`acs_nav_${index}`),...['only','pure','either','open'].map(kind=>`acs_so_${kind}`)];
 for(const model of navModels){
  if(!Object.hasOwn(collection.models,model))throw new Error('navigation model missing');
  for(let pos=0;pos<=1921;pos++)requireCase('navigation',`${model}:at:${pos}`,'navigation_at',args=>args.model===model&&args.pos===pos);
 }
 for(const kind of ['mod10','mod11'])for(let digits=0;digits<=999;digits++){
  requireCase('validation',`${kind}:digits:${digits}`,'self_check_digit_ok',args=>args.kind===kind&&args.value===String(digits).padStart(3,'0'));
 }
}

/** Reject original/output aliases and compute/serialize everything before the first output mutation. */
async function main(){
 const [sourceArg,outputArg,...extra]=process.argv.slice(2);
 if(!sourceArg||!outputArg||extra.length||Number(process.versions.node.split('.')[0])!==26)throw new Error('usage/runtime');
 const root=await realpath(resolve(sourceArg));
 if(root!==resolve(sourceArg))throw new Error('source alias');
 const requested=resolve(outputArg),parent=await realpath(dirname(requested));
 if(parent!==dirname(requested))throw new Error('output ancestor alias');
 const output=join(parent,basename(requested));
 if(!outside(root,output))throw new Error('inside original');
 try{await lstat(output);throw new Error('output exists');}catch(error){if(error.code!=='ENOENT')throw error;}
 // No application settings, Node hooks, or credentials reach the original pure modules.
 for(const key of Object.keys(process.env))if(!['SYSTEMROOT','WINDIR'].includes(key.toUpperCase()))delete process.env[key];
 process.env.PATH=process.platform==='win32'?dirname(process.execPath):'/usr/bin:/bin';
 const git=(...args)=>execFileSync('git',['-C',root,...args],{encoding:'utf8',stdio:['ignore','pipe','pipe']});
 const source_commit=git('rev-parse','HEAD').trim();
 if(source_commit!==SOURCE_COMMIT)throw new Error('source commit');
 // Buffer and broad barrels are provenance only; importing them would cross the pure-module boundary.
 const selected=new Set([
  ...Object.values(MODULES).map(name=>`packages/tn5250/src/screen/${name}.ts`),
  'packages/tn5250/src/screen/types.ts','packages/tn5250/src/screen/buffer.ts',
  'packages/tn5250/src/protocol/constants.ts','packages/tn5250/src/index.ts','packages/tn5250/src/browser.ts',
 ]);
 const tracked=git('ls-files','-z').split('\0');
 const originals=tracked.filter(path=>/^packages\/(base|ebcdic)\/src\/.*\.ts$/.test(path)||selected.has(path)).sort();
 if([...selected].some(path=>!originals.includes(path)))throw new Error('missing source');
 const paths=[...new Set([
  'package.json',...['base','ebcdic','tn5250'].map(name=>`packages/${name}/package.json`),
  ...originals.flatMap(path=>[path,path.replace('/src/','/dist/').replace(/\.ts$/,'.js'),path.replace('/src/','/dist/').replace(/\.ts$/,'.d.ts')]),
 ])].sort();
 /** Fingerprint canonical files, not symlink targets outside or aliases inside the original tree. */
 const fingerprint=async()=>{
  const result={};
  for(const path of paths){
   const requested=join(root,path),actual=await realpath(requested);
   if(actual!==requested||outside(root,actual))throw new Error('source alias');
   result[path]=hash(await readFile(actual));
  }
  return result;
 };
 const sources=await fingerprint();
 const require=createRequire(join(root,'packages/tn5250/package.json'));
 /** Package aliases must still resolve to their original owners after collection. */
 const checkOwners=async()=>{
  for(const name of ['base','ebcdic']){
   if(await realpath(require.resolve(`@ts5250/${name}`))!==join(root,`packages/${name}/dist/index.js`))throw new Error('dependency owner');
  }
  if(await realpath(require.resolve('@ts5250/ebcdic/codec'))!==join(root,'packages/ebcdic/dist/codec.js'))throw new Error('codec owner');
 };
 await checkOwners();
 const modules={};
 for(const [name,path]of Object.entries(MODULES))modules[name]=await import(pathToFileURL(join(root,`packages/tn5250/dist/screen/${path}.js`)).href);
 modules.codec=await import(pathToFileURL(join(root,'packages/ebcdic/dist/codec.js')).href);
 const collection=await collectCases(modules);
 checkCollection(collection);
 checkCoverage(collection);
 const references=Object.fromEntries(Object.entries(MODULES).map(([name,path])=>[name,{source:`packages/tn5250/src/screen/${path}.ts`,compiled:`packages/tn5250/dist/screen/${path}.js`}]));
 references.codec={source:'packages/ebcdic/src/codec.ts',compiled:'packages/ebcdic/dist/codec.js'};
 const fixture={schema_version:1,source_commit,oracle_runtime:{node:process.version,v8:process.versions.v8},sources,references,
  value_model:{strings:'raw UTF16 units',numbers:'big endian IEEE754 bits; explanatory finite value/special',arrays:'items or rle length/runs; fully restorable',optional:'own undefined tagged; absent object entry remains absent',typed_arrays:'explicit array projection; reference identity only in js_observation',scope:'original_replay / intentional_correction (old outcome only) / js_observation',models:'modelId maps to tagged snapshot; args reference IDs without rewriting observations'},
  models:collection.models,groups:collection.groups};
 checkJson(fixture);
 checkTags(fixture);
 const serialized=JSON.stringify(fixture)+'\n';
 if(!serialized.isWellFormed()||serialized.includes(root)||serialized.includes(output))throw new Error('serialization');
 JSON.parse(serialized);
 await checkOwners();
 if(JSON.stringify(sources)!==JSON.stringify(await fingerprint())||git('rev-parse','HEAD').trim()!==source_commit)throw new Error('source changed');
 await mkdir(output);
 await writeFile(join(output,'fixtures.json'),serialized,{flag:'wx'});
 process.stderr.write(JSON.stringify({event:'tn5250-screen-oracle',groups:Object.fromEntries(GROUPS.map(name=>[name,collection.groups[name].cases.length])),models:Object.keys(collection.models).length,bytes:Buffer.byteLength(serialized),sha256:hash(serialized),sources:paths.length})+'\n');
}
main().catch(()=>{process.stderr.write('TN5250 screen oracle failed (Node26, compiled source and new outside output directory required)\n');process.exitCode=1;});

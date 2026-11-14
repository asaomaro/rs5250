/** 原版のpure SCSだけを採取する。通常build/testから起動しない。 */
import {lstat,realpath,readFile,mkdir,writeFile} from 'node:fs/promises';
import {resolve,relative,dirname,basename,join,isAbsolute,sep} from 'node:path';
import {pathToFileURL} from 'node:url';
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {units,text,tagged,restore,observe} from './values.mjs';

const original='original_replay', correction='intentional_correction', jsOnly='js_observation';
const word=n=>[(n>>8)&255,n&255];
const dgl=(type,sel,...positions)=>[0x2b,0xfd,4+positions.length*2,0,type,sel,...positions.flatMap(word)];
const sfss=(h,v=0x10)=>[0x2b,0xfd,4,2,h,v];
const spcc=n=>[0x2b,0xfd,4,3,...word(n)];
const wide=[0x0e,0x45,0x79,0x0f];

/** decodeはジョブ全体単位。複数jobsでは同じinstanceのSPCCを観測する。 */
function decoderCases(module,codecModule){
  const cases=[];
  function add(id,bytes,ccsid=939,scope=original){addJobs(id,[bytes],ccsid,scope);}
  function addJobs(id,jobs,ccsid=939,scope=original){
    const warnings=[];
    let decoder;
    const creation=observe(()=>{decoder=new module.ScsDecoder(ccsid,m=>warnings.push(units(m)));return true;});
    const outcomes=decoder?jobs.map(bytes=>{warnings.length=0;const result=observe(()=>decoder.decode(Uint8Array.from(bytes)));return {...result,warnings:[...warnings]};}):[];
    cases.push({id,scope,ccsid:tagged(ccsid),jobs,creation,outcomes});
  }
  for(let b=0;b<256;b++)add(`byte:${b.toString(16).padStart(2,'0')}`,[0xc1,b,0xc2],37,b===255?correction:original);
  for(const ccsid of [37,273,290,1027,930,939,1399,5026,5035,931,0,300,16684,99999,-1,NaN,Infinity,0.5])add(`codec:${String(ccsid)}`,[0xc1,...wide,0xc2],ccsid,ccsid===290?correction:typeof ccsid==='number'&&(!Number.isInteger(ccsid)||ccsid<0)?jsOnly:original);
  const commands=[
    ['cr',[13]],['nl',[21]],['irs',[30]],['lf',[37]],['vt',[11]],['ff',[12]],['bs',[22]],['ht',[5]],
    ['sa',[40,0x41,0xc2]],['vcs',[4,0xc1]],['ge',[8,0xc1]],['trn',[53,4,0xc1,64,13,0xc2]],['atrn',[3,3,0xc1,12,0xc2]],
    ...[0x4c,0xc0,0xc4,0xc8,0x00].map(fn=>[`pp:${fn}`,[52,fn,3]]),
    ...[0xc1,0xc2,0xc6,0xc8,0xca,0xd1,0xd2,0xd3,0xd4,0xfd,0xfe].map(cls=>[`2b:${cls}`,[43,cls,4,1,0,5]]),
    ['unknown-printable',[43,0xc3]],['unknown-control',[43,7]],
    ...[-32768,-1,0,1,2,3,32767].map(n=>[`spcc:${n}`,spcc(n)]),
    ...[0,1,2,3,4,5].map(len=>[`fd-spcc-len:${len}`,[43,0xfd,len,3,0,0,0]]),
    ...[0,1,2,3,4,5].map(len=>[`fd-sfss-len:${len}`,[43,0xfd,len,2,0x20,0x08,0]]),
    ...[8,0x10,0x20,0,255].flatMap(h=>[8,0x10,0x20].map(v=>[`sfss:${h}:${v}`,sfss(h,v)])),
    ...[-32768,-1,0,1,32767].map(n=>[`ssld:${n}`,[43,0xd2,4,0x15,...word(n)]]),
    ...[-1,0,1,10,11,12,13,14,15,16,20,21,255,256,32767].map(n=>[`scd:${n}`,[43,0xd2,4,0x29,...word(n)]]),
    ...[0,1,2,3,4,8,9,10,11,255].flatMap(type=>[0,0x40,0x80,0xc0,1].map(sel=>[`dgl:${type}:${sel}`,dgl(type,sel,0,720)])),
    ...[-1,0,1,255].flatMap(value=>[0x4c,0xc0,0xc4,0xc8].map(fn=>[`pp-value:${fn}:${value}`,[52,fn,value&255]])),
    ...[0xc1,0xc2,0xc6,0xc8,0xca,0xd1,0xd2,0xd3,0xd4,0xfd,0xfe].flatMap(cls=>[0,1,2].map(len=>[`2b-len:${cls}:${len}`,[43,cls,len,...Array(Math.max(0,len-1)).fill(0)]])),
    ['dgl-signed',dgl(0,0x80,-32768,-1,0,32767)],['dgl-odd',[43,0xfd,7,0,0,0x40,0,0,0]],['dgl-clear',[43,0xfd,2,0]],
  ];
  for(const [id,command] of commands){
    const special=id.startsWith('sfss')||id.startsWith('fd-sfss');
    add(`command:${id}`,[0xc1,...command,0xc2],939,special?correction:original);
    for(let cut=0;cut<command.length;cut++)add(`eof:${id}:${cut}`,[0xc1,...command.slice(0,cut)],939,correction);
  }
  const vectors=[
    ['empty',[]],['only-ht',[5]],['only-nl',[21]],['only-shifts',[14,15]],['ff-only',[12]],['ff-empty',[0xc1,12,12,0xc2,12]],
    ['ff-tail',[0xc1,12,0xc2]],['tail-no-ff',[0xc1]],['dbcs',[0xc1,...wide,0xc2]],
    ['dbcs-redundant',[14,14,0x45,0x79,14,0x45,0x79,15,15,0xc1]],
    ['dbcs-unclosed-nl',[14,0x45,0x79,21,0x47,0x4f,15]],['dbcs-unclosed-ff',[14,0x45,0x79,12,0x47,0x4f,15]],
    ['dbcs-odd',[14,0x45]],['dbcs-control-trail',[14,0x45,12,0xc1,15,12]],['dbcs-undefined',[14,0xc1,0xc2,15,12]],
    ['overprint',[0xc1,0xc2,13,0xe7,0xe8]],['overprint-same',[0xc1,13,0xc1,13,0xc1]],['overprint-spaces',[0xc1,0xc2,13,64,64]],
    ['wide-raw-stale',[...spcc(0),0xc1,0xc2,13,...wide]],['wide-continuation-overwrite',[...spcc(0),...wide,52,0xc0,2,0xc1]],
    ['double-last',[...sfss(0x20),0xc1]],['half-only',[...sfss(8),0x81]],['half-to-double',[...sfss(8),0xc1,...sfss(0x20),0xc2]],
    ['scale-stash',[...sfss(0x20,0x20),0xc1,13,...sfss(0x10),0xc2]],['scale-ff',[...sfss(0x20,8),0xc1,12,0xc2]],
    ['dbcs-wide-space',[14,0x45,0x79,64,64,0x47,0x4f,15]],
    ['vertical-clear',[...dgl(0,0x40,144,144,720),0xc1,21,0xc2,21,...dgl(0,0x80,0,720)]],
    ['vertical-backwards',[...dgl(0,0x40,144),21,21,52,0xc4,1,...dgl(0,0)]],
    ['vertical-ff',[...dgl(0,0x40,144),21,12,21,...dgl(0,0)]],
    ['zero-position',[52,0xc0,0,0xc1,52,0xc0,1,0xc2]],
  ];
  for(const [id,bytes]of vectors)add(`vector:${id}`,bytes,939,['dbcs-control-trail','dbcs-undefined','double-last','half-only','half-to-double','scale-stash','scale-ff'].includes(id)?correction:original);
  for(const control of [0,3,4,5,8,11,12,13,14,15,21,22,30,37,40,43,52,53,63])add(`dbcs-trail:${control}`,[14,0x45,control,0xc1,15,12],939,correction);
  for(const n of [32766,32767,32768]){
    add(`row-limit:${n}`,[...Array(n-1).fill(21),0xc1],37);
    add(`col-limit:${n}`,[...Array(n-1).fill(5),0xc1],37);
  }
  add('vertical-over-max',[...dgl(0,0x40,0),...Array(32768).fill(21),...dgl(0,0)],37,correction);
  addJobs('jobs:spcc-persists',[[...spcc(0),0xc1],[0xc1,...wide,0xc2],[],[0xc1,...wide]],939);
  addJobs('jobs:scale-mode-reset',[[...sfss(0x20,0x20),14,0x45,0x79],[0xc1,0xc2]],939,correction);
  addJobs('jobs:spcc-default-reset',[[...spcc(0)],[43,0xfd,2,3,0xc1,...wide]],939);
  const codec=codecModule.codecForCcsid(1399);
  for(let pair=0;pair<=0xffff;pair++){if(codec.decodeDbcsPair(pair>>8,pair&255)>0xffff){add('dbcs-supplementary',[14,pair>>8,pair&255,15,0xc1],1399);break;}}
  return {cases};
}

/** 公開pure関数の値域を観測し、Rust型外の入力は別scopeにする。 */
function reportCases(module){
  const cases=[];
  function add(id,fn,args,scope=original){const encoded=tagged(args);cases.push({id,scope,function:fn,args:encoded,outcome:observe(()=>module[fn](...restore(encoded)))});}
  const strings=['','A','日本','a日b','\u0000','\u001f','\u007f','\u009f','\ufffd','\u3000','😀','𠀋',text([0xd800]),text([0xdc00]),text([65,0xd800,66,0xdc00]),'\u0000A','\ufffdA'];
  for(let i=0;i<strings.length;i++){
    const s=strings[i];add(`display:${i}`,'displayableChar',[s]);
    for(const alt of [undefined,'kana','latin']){
      add(`segments:${i}:${alt}`,'reportLineSegs',[s,[0x81,undefined,0x82,0x83],alt]);
      add(`has-alt:${i}:${alt}`,'lineHasAlt',[s,[0x81,undefined,0x82,0x83],alt],alt===undefined?jsOnly:original);
      add(`glyph:${i}:${alt}`,'overGlyphView',[{text:s,scale:0.5,raw:0x81},alt]);
    }
  }
  for(let byte=0;byte<256;byte++)for(const reading of ['kana','latin'])add(`byte:${byte}:${reading}`,'reportLineSegs',['a',[byte],reading]);
  for(const n of [NaN,Infinity,-Infinity,-0,-1,0,0.5,1,2,1e-7,1e21]){
    add(`glyph-scale:${String(n)}:${Object.is(n,-0)}`,'overGlyphView',[{text:'a',scale:n,raw:129}]);
    add(`rule:${String(n)}:${Object.is(n,-0)}`,'ruleLook',[{dotted:true,weight:n}],jsOnly);
  }
  for(const weight of ['thin','bold','pair','unknown',undefined])for(const dotted of [false,true])add(`rule:${weight}:${dotted}`,'ruleLook',[{weight,dotted}],weight==='unknown'||weight===undefined?jsOnly:original);
  for(const raw of [[],[undefined],[null],[-1],[256],[NaN],[Infinity],[-0],[0.5]]){
    add(`raw:${cases.length}`,'reportLineSegs',['a',raw,'kana'],raw.some(x=>x!==undefined&&(!Number.isInteger(x)||x<0||x>255))?jsOnly:original);
  }
  add('segments:defaults','reportLineSegs',['ABC']);
  for(const hex of ['7ff8000000000001','fff8000000000002','0000000000000001','8000000000000001','7fefffffffffffff']){const number=restore({kind:'number',bits:hex});add(`glyph-scale-bits:${hex}`,'overGlyphView',[{text:'A',scale:number}]);}
  return {cases};
}

/** HTMLは新paintを持たない原版のlegacy観測。全出力をraw UTF16で保存する。 */
function htmlCases(module,fonts){
  const cases=[];
  const page={rows:2,cols:8,lines:['a日<&"\'','B'],raw:[[129,undefined,undefined,193],[194]],shifts:[[{col:2,width:1,kind:'so'},{col:5,width:0,kind:'si'}],[]],decor:[{glyphs:[{x:0,text:'a',scale:0.5,raw:129},{x:2,text:'日',scale:0.5}],h:[{x1:0,x2:5,dotted:false,weight:'pair'}],v:[{x:2,dotted:true,weight:'bold'}]},undefined]};
  function add(id,pages=[page],meta={},style={},scope=original){const args=tagged([pages,meta,style]);cases.push({id,scope,args,outcome:observe(()=>module.renderSpoolHtml(...restore(args)))});}
  add('default');add('empty',[]);add('blank',[{rows:0,cols:0,lines:[]}]);add('pages',[page,{rows:0,cols:0,lines:[]},page]);
  for(const shiftMarks of ['none','dim','strong'])add(`shift:${shiftMarks}`,[page],{}, {shiftMarks});
  for(const host of ['kana','latin'])for(const initial of [undefined,'kana','latin'])add(`reading:${host}:${initial}`,[page],{}, {sbcs:{host,initial}},correction);
  for(const entry of fonts.EVIDENCE_FONTS)add(`font:${entry.id}`,[page],{}, {font:entry.id});
  for(const font of ['', 'missing',text([0xd800])])add(`font-boundary:${cases.length}`,[page],{}, {font});
  for(const key of ['capturedAt','sessionId','host','spoolId','title','note'])for(const value of ['', '<>&"\'\r\n'+text([0xd800,65,0xdc00])])add(`meta:${key}:${value.length}`,[page],{[key]:value});
  add('raw-only',[{rows:1,cols:1,lines:[''],decor:[{glyphs:[{x:0,text:'a',scale:0.5,raw:129}]}]}],{}, {sbcs:{host:'latin',initial:'kana'}},correction);
  for(const n of [NaN,Infinity,-Infinity,-0,-1,0.5,1e-7,1e21])add(`geometry:${String(n)}:${Object.is(n,-0)}`,[{rows:1,cols:1,lines:['A'],decor:[{glyphs:[{x:n,text:'日',scale:n}],h:[{x1:n,x2:n,dotted:true,weight:'thin'}]}]}]);
  for(const n of [-1,0.5,NaN,Infinity,-0])add(`js-cols:${String(n)}:${Object.is(n,-0)}`,[{rows:1,cols:n,lines:['A']}],{},{},jsOnly);
  add('property-undefined',[{rows:1,cols:1,lines:['A'],raw:undefined,shifts:undefined,decor:undefined}]);
  return {scope:'legacy HTML only; no source paint model exists',cases};
}

function primitives(){
  const inputs=['','A',text([0xd800,65,0xdc00]),'😀𠀋',...['\u0009','\u000a','\u000b','\u000c','\u000d','\u0020','\u00a0','\u1680','\u2000','\u2001','\u2002','\u2003','\u2004','\u2005','\u2006','\u2007','\u2008','\u2009','\u200a','\u2028','\u2029','\u202f','\u205f','\u3000','\ufeff','\u0085','\u180e','\u200b'].map(c=>c+'A'+c)];
  return {cases:inputs.map((s,id)=>({id:`text:${id}`,input_units:units(s),for_of_units:[...s].map(units),trim_end_units:units(s.trimEnd()),trim_units:units(s.trim())}))};
}

/** 原版外の新規先だけ受理する。完了前にoutputを作らない。 */
async function main(){
  const [sourceArg,outputArg,...extra]=process.argv.slice(2);if(!sourceArg||!outputArg||extra.length)throw new Error('usage');
  for(const key of Object.keys(process.env))if(!['PATH','SYSTEMROOT','WINDIR'].includes(key.toUpperCase()))delete process.env[key];
  const root=await realpath(resolve(sourceArg));const requested=resolve(outputArg);const parent=await realpath(dirname(requested));const output=join(parent,basename(requested));
  // Reject symlink ancestors, rather than silently writing through an alias.
  if(parent!==dirname(requested))throw new Error('output symlink parent');
  const rel=relative(root,output);if(!rel||(!isAbsolute(rel)&&rel!=='..'&&!rel.startsWith(`..${sep}`)))throw new Error('output inside original');
  try{await lstat(output);throw new Error('output exists');}catch(error){if(error.code!=='ENOENT')throw error;}
  const source_commit=execFileSync('git',['-C',root,'rev-parse','HEAD'],{encoding:'utf8'}).trim();
  const tracked=execFileSync('git',['-C',root,'ls-files','-z'],{encoding:'utf8'}).split('\0');
  const originals=tracked.filter(path=>/^packages\/(base|ebcdic|scs)\/src\/.*\.ts$/.test(path)).sort();if(!originals.some(p=>p==='packages/scs/src/scs.ts'))throw new Error('source missing');
  const paths=[...['base','ebcdic','scs'].map(p=>`packages/${p}/package.json`),...originals.flatMap(p=>[p,p.replace('/src/','/dist/').replace(/\.ts$/,'.js'),p.replace('/src/','/dist/').replace(/\.ts$/,'.d.ts')])].sort();
  const sources={};for(const path of paths){const actual=await realpath(join(root,path));const rel=relative(root,actual);if(isAbsolute(rel)||rel==='..'||rel.startsWith(`..${sep}`))throw new Error('outside source');sources[path]=createHash('sha256').update(await readFile(actual)).digest('hex');}
  const module=await import(pathToFileURL(join(root,'packages/scs/dist/index.js')).href);
  const codecModule=await import(pathToFileURL(join(root,'packages/ebcdic/dist/codec.js')).href);
  const fonts=await import(pathToFileURL(join(root,'packages/base/dist/evidence-fonts.js')).href);
  const fixture={schema_version:1,source_commit,oracle_runtime:{node:process.version},sources,
    value_model:{strings:'UTF16 unit arrays; no lossy conversion',numbers:'Every semantic JS number stores big-endian IEEE754 bits as 16 hex digits; value/special is explanatory',objects:'Sorted own enumerable keys, own undefined distinct from missing; fixed synthetic plain objects',arrays:'items or encoding=rle,length,runs:[{count,item}]; expand in order preserving every value. Read holes as undefined; descriptor/prototype/identity and hole presence are outside parent:T13 boundary',binary:'jobs and unit arrays use structural u8/u16 integers',scope:'Pure compiled original only; no host/ACS/user settings. intentional_correction preserves legacy outcomes, not correction targets. No source paint model.'},
    decoder:decoderCases(module,codecModule),report:reportCases(module),html:htmlCases(module,fonts),primitives:primitives()};
  const serialized=JSON.stringify(fixture)+'\n';
  if(serialized.includes(root)||serialized.includes(output)||!serialized.isWellFormed())throw new Error('unsafe serialization');
  // Roundtrip the complete tagged graph before any output mutation.
  JSON.parse(serialized);
  await mkdir(output);await writeFile(join(output,'fixtures.json'),serialized,{flag:'wx'});
  process.stderr.write(`SCS oracle: decoder=${fixture.decoder.cases.length} report=${fixture.report.cases.length} html=${fixture.html.cases.length} primitives=${fixture.primitives.cases.length} sources=${paths.length}\n`);
}
main().catch(()=>{process.stderr.write('SCS oracle failed (compiled source and new outside output directory required)\n');process.exitCode=1;});

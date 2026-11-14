/** Pure entry observations: inputs are synthetic, outputs always come from compiled original calls. */
import {createHash} from 'node:crypto';
import {tagged,restore,observe,text,OracleFailure} from './values.mjs';
export const original='original_replay', correction='intentional_correction', jsOnly='js_observation';
export const project=value=>value instanceof Uint8Array?[...value]:Array.isArray(value)?value.map(project):value&&Object.getPrototypeOf(value)===Object.prototype?Object.fromEntries(Object.entries(value).map(([k,v])=>[k,project(v)])):value;
export function collector(){const cases=[];return {cases,add(id,operation,args,call,scope=original,correctionGroup){if(scope===correction&&!correctionGroup)throw new OracleFailure('missing correction group');const encoded=tagged(args);const decoded=restore(encoded);cases.push({id,scope,...(correctionGroup?{correction_group:correctionGroup}:{}),operation,args:encoded,outcome:observe(()=>call(decoded),project)});}};}
const special=[-0,-1,0.5,256,65536,NaN,Infinity,-Infinity];

/** Reader state is sampled even after an original exception; borrowed view identity is separate. */
export function protocolCases(m){
 const c=collector();
 for(let b=0;b<256;b++){
  c.add(`reader:u8:${b}`,'reader',[b],a=>{const r=new m.bytes.ByteReader(Uint8Array.from(a));return {peek:r.peek(),ahead:r.peekAt(0),first:r.u8(),offset:r.offset,remaining:r.remaining};});
  c.add(`writer:u8:${b}`,'writer_u8',[b],([v])=>{const w=new m.bytes.ByteWriter();return w.u8(v).toUint8Array();});
  c.add(`helpers:${b}`,'control_attribute',[b],([v])=>({control:m.constants.isControlData(v),text:m.constants.controlDataText(v),attribute:m.constants.isAttribute(v)}));
  c.add(`gds:flag:${b}`,'parse',[0,11,18,160,0,0,4,b,255,b,90],a=>m.gds.parseRecord(Uint8Array.from(a)));
 }
 for(const data of [[],[1],[1,2],[1,2,3]])for(const operation of ['peek','peekAt','peekUpTo','u8','u16','bytes','skip'])for(const n of [0,1,2,4]){
  c.add(`reader:${data.length}:${operation}:${n}`,'reader_operation',{data,operation,n},a=>{const r=new m.bytes.ByteReader(Uint8Array.from(a.data));const outcome=observe(()=>r[a.operation](a.n),project);return {outcome,offset:r.offset,remaining:r.remaining};});
 }
 for(const n of special)c.add(`reader:js:${String(n)}:${Object.is(n,-0)}`,'reader_js',[n],([v])=>{const r=new m.bytes.ByteReader(Uint8Array.from([1,2,3]));const first=r.bytes(v);return {first,offset:r.offset,remaining:r.remaining,next:observe(()=>r.peek())};},jsOnly);
 for(const n of special)for(const operation of ['peekAt','peekUpTo','skip'])c.add(`reader:index-js:${operation}:${c.cases.length}`,operation,[n],([v])=>{const r=new m.bytes.ByteReader(Uint8Array.from([1,2,3]));return {outcome:observe(()=>r[operation](v),project),offset:r.offset,remaining:r.remaining};},jsOnly);
 c.add('reader:view','reader_view',[],()=>{const source=Uint8Array.from([1,2,3]);const r=new m.bytes.ByteReader(source);const a=r.bytes(2),b=r.peekUpTo(1);source[0]=9;a[1]=8;b[0]=7;return {source:[...source],view:[...a],tail:[...b],same_buffer:a.buffer===source.buffer};},jsOnly);
 for(const n of [...special,0,1,255,65535])c.add(`writer:number:${String(n)}:${Object.is(n,-0)}`,'writer_number',[n],([v])=>{const w=new m.bytes.ByteWriter();w.u8(v).u16(v).bytes([v]);return {bytes:[...w.toUint8Array()],length:w.length};},Number.isInteger(n)&&n>=0&&n<=255&&!Object.is(n,-0)?original:jsOnly);
 for(const n of [0,1,255,256,32767,65535])c.add(`writer:u16:${n}`,'writer_u16',[n],([v])=>new m.bytes.ByteWriter().u16(v).toUint8Array());
 for(const n of [0,1,255,256,65535,65536,0xffffffff])c.add(`negative:${n}`,'negative',[n],([v])=>m.gds.buildNegativeResponse(v));
 const valid=m.gds.buildRecord(3,Uint8Array.from([4,255,90]));
 for(let cut=0;cut<=valid.length;cut++){let data=[...valid.slice(0,cut)];if(cut>=2){data[0]=cut>>8;data[1]=cut&255;}c.add(`gds:trunc:${cut}`,'parse',data,a=>m.gds.parseRecord(Uint8Array.from(a)));}
 for(let header=0;header<256;header++){
  const length=Math.max(10,6+header),data=Array(length).fill(0);data[0]=length>>8;data[1]=length&255;data[2]=18;data[3]=160;data[6]=header;data[9]=3;
  c.add(`gds:header:${header}`,'parse',data,a=>m.gds.parseRecord(Uint8Array.from(a)));
 }
 for(const data of [[0,10,0,0,0,0,4,0,0,0],[0,12,18,160,0,0,4,0,0,0],[]])c.add(`gds:invalid:${c.cases.length}`,'parse',data,a=>m.gds.parseRecord(Uint8Array.from(a)));
 for(let mask=0;mask<32;mask++){const flags=Object.fromEntries(['err','atn','srq','trq','hlp'].map((k,i)=>[k,!!(mask&(1<<i))]));c.add(`gds:build:${mask}`,'build',{opcode:255,data:[0,255],flags,flag2:128},a=>m.gds.buildRecord(a.opcode,Uint8Array.from(a.data),a.flags,a.flag2));}
 for(const n of [65524,65525,65526])c.add(`gds:length:${n}`,'build',{length:n,fill:90},a=>{const bytes=m.gds.buildRecord(3,new Uint8Array(a.length).fill(a.fill));return {bytes:[...bytes],parse:observe(()=>m.gds.parseRecord(bytes),project)};},n>65525?correction:original,n>65525?'gds-length':undefined);
 for(const value of [1,'true',null,undefined,[],{}])c.add(`gds:flags-js:${c.cases.length}`,'build_flags_js',[value],([v])=>m.gds.buildRecord(3,Uint8Array.from([90]),{err:v,atn:v,srq:v,trq:v,hlp:v},0),jsOnly);
 c.add('gds:borrowed','parse_view',[],()=>{const b=m.gds.buildRecord(3,Uint8Array.from([1]));const parsed=m.gds.parseRecord(b);parsed.data[0]=9;return {source:[...b],parsed,same_buffer:parsed.data.buffer===b.buffer};},jsOnly);
 c.add('writer:copy','writer_copy',[1,2],a=>{const w=new m.bytes.ByteWriter();w.bytes(Uint8Array.from(a));const first=w.toUint8Array();first[0]=99;return {first:[...first],second:[...w.toUint8Array()],length:w.length};},jsOnly);
 c.add('gds:client-flag2','CLIENT_FLAG2',[],()=>m.gds.CLIENT_FLAG2);
 c.add('constants','exports',[],()=>Object.fromEntries(Object.entries(m.constants).filter(([,v])=>typeof v!=='function')));
 c.add('telnet:constants','exports',[],()=>({...m.telnetConstants}));
 return {cases:c.cases};
}

/** Names are raw UTF16; random provider calls and canRetry before/after are observed. */
export function deviceCases(m){
 const c=collector(),strings=['','a','plain01','LONGPLAINNAME','abc99','1234567899','12345678901234567890','ßİı日','😀',text([0xd800]),text([0xdc00])];
 for(const s of [...strings,'*','%','=','+','&','&COMPN','&USERN','T%*&USERN','+&COMPN=','&UNKNOWN'])for(const fn of ['hasDeviceNameSymbols','upperDeviceName','nextDeviceName'])c.add(`${fn}:${c.cases.length}`,fn,[s],([v])=>m.device[fn](v));
 for(const name of ['D'+'9'.repeat(21),'D'+'9'.repeat(22),'D'+'9'.repeat(309),'D'+'0'.repeat(310)+'1','D\r123','D\n123','D123\r','D123\n','\r123','\n123'])c.add(`numeric-suffix:${c.cases.length}`,'nextDeviceName',[name],([value])=>m.device.nextDeviceName(value));
 const patterns=['plain','plain01','abc99','1234567890','*','%','%*','D=','D==','D===','====','*=%+&COMPN','T%*&USERN','&COMPN','+&COMPN','&USERN','+&USERN','&UNKNOWN','&compn=','1234567890=','12345678901&USERN','ßßßßßß','😀*=',text([0xd800,61])];
 for(const pattern of patterns)for(const printer of [false,true]){
  const scope=pattern==='12345678901&USERN'?correction:original;
  c.add(`generator:${c.cases.length}`,'generator',{pattern,env:{printer,sessionName:'azZ',computerName:'SYNTHETIC-COMPUTER',userName:'SYNTHETIC-USER',startIndex:0},random:0.5,count:40,retryPlain:true},a=>{
   let calls=0;const env={...a.env,random:()=>{calls++;return a.random;}};const g=new m.device.DeviceNameGenerator(a.pattern,env,a.retryPlain);const steps=[];for(let i=0;i<a.count;i++){const before={current:g.current,retry:g.canRetry()};steps.push({before,next:g.next(),current:g.current,retry:g.canRetry(),random_calls:calls});}return steps;
  },scope,scope===correction?'device-pattern':undefined);
 }
 for(const startIndex of [0,1,9])for(const pattern of ['=','==','==='])for(const random of [0,0.999999])c.add(`sequence:${pattern}:${startIndex}:${random}`,'generator_sequence',{pattern,startIndex,random,count:pattern==='=='?1300:40},a=>{let calls=0;const g=new m.device.DeviceNameGenerator(a.pattern,{startIndex:a.startIndex,random:()=>{calls++;return a.random;}});return {steps:Array.from({length:a.count},()=>({value:g.next(),retry:g.canRetry()})),random_calls:calls};});
 for(const random of [0,0.999999])c.add(`digest:triple:${random}`,'device_digest',{pattern:'D===',startIndex:0,random,count:46658},a=>{
  let calls=0;const g=new m.device.DeviceNameGenerator(a.pattern,{startIndex:a.startIndex,random:()=>{calls++;return a.random;}});
  const digest=createHash('sha256'),samples=[];let exhaustedAt=null,previousRetry;
  for(let index=0;index<a.count;index++){
   const value=g.next(),retry=g.canRetry();
   const frame=Buffer.alloc(4+value.length*2+1);frame.writeUInt32BE(value.length,0);
   for(let unit=0;unit<value.length;unit++)frame.writeUInt16BE(value.charCodeAt(unit),4+unit*2);
   frame[frame.length-1]=retry?1:0;digest.update(frame);
   if(!retry&&exhaustedAt===null)exhaustedAt=index;
   if(index<3||index>=a.count-3||retry!==previousRetry)samples.push({index,value,retry});
   previousRetry=retry;
  }
  return {sha256:digest.digest('hex'),samples,exhausted_at:exhaustedAt,random_calls:calls,current:g.current};
 });
 for(const sessionName of [undefined,'','a','A','ab','abc','😀x',text([0xd800])])c.add(`session:${c.cases.length}`,'generator_session',[sessionName],([s])=>{const g=new m.device.DeviceNameGenerator('*',{sessionName:s});return [g.next(),g.next()];});
 for(const pattern of ['&COMPN','&USERN','%*','D='])c.add(`missing:${pattern}`,'generator_missing',[pattern],([p])=>{const g=new m.device.DeviceNameGenerator(p);return [g.current,g.canRetry(),g.next(),g.canRetry(),g.next()];});
 for(const random of [-1,1,NaN,Infinity])c.add(`random:js:${c.cases.length}`,'generator_random',[random],([r])=>{let calls=0;const g=new m.device.DeviceNameGenerator('==',{random:()=>{calls++;return r;}});return {next:g.next(),again:g.next(),calls};},jsOnly);
 c.add('random:throws','generator_random_throw',[],()=>{let calls=0;const g=new m.device.DeviceNameGenerator('==',{random:()=>{calls++;throw new Error('synthetic RNG failure');}});return {first:observe(()=>g.next()),second:observe(()=>g.next()),calls};},jsOnly);
 c.add('env:live','generator_live',[],()=>{const env={sessionName:'a',userName:'FIRST',printer:false};const g=new m.device.DeviceNameGenerator('%*&USERN',env);const first=g.next();env.sessionName='z';env.userName='SECOND';env.printer=true;return {first,second:g.next()};},jsOnly);
 for(const startIndex of special)c.add(`start:js:${c.cases.length}`,'generator_js',[startIndex],([n])=>{const g=new m.device.DeviceNameGenerator('D=',{startIndex:n});return [g.next(),g.next(),g.canRetry()];},jsOnly);
 return {cases:c.cases};
}

/** Cover finite typed vocabularies and retain prototype-only return types as observations. */
export function vocabularyCases(m){
 const c=collector();const keys=['Enter',...Array.from({length:24},(_,i)=>`F${i+1}`),'PageUp','PageDown','Clear','Help','Print','RecordBackspace','PA1','PA2','PA3','SysReq','Attn','TestRequest'];
 for(const key of keys)c.add(`aid:key:${key}`,'aidCodeOf',[key],([v])=>m.aid.aidCodeOf(v));
 for(let b=0;b<256;b++)c.add(`aid:byte:${b}`,'aidKeyForCode',[b],([v])=>m.aid.aidKeyForCode(v));
 for(const key of ['','F0','F25','enter','constructor',null,1])c.add(`aid:js:${c.cases.length}`,'aidCodeOf',[key],([v])=>m.aid.aidCodeOf(v),jsOnly);
 for(const ccsid of [0,37,273,930,939,1399,931,5035,5026,300,16684,0xffffffff]){
  for(const screen of ['24x80','27x132'])c.add(`terminal:${ccsid}:${screen}`,'terminalTypeFor',[ccsid,screen],a=>({type:m.terminal.terminalTypeFor(...a),dbcs:m.terminal.isDbcsCcsid(a[0])}));
  for(const transform of [undefined,'','*SYNTH_SUFFIX','_SUFFIX'])c.add(`printer:${ccsid}:${transform}`,'printerDeclaration',[ccsid,transform],a=>({declaration:m.terminal.printerDeclaration(...a),terminal:m.terminal.printerTerminalTypeFor(a[0],a[1]!==undefined)}));
 }
 const codes=m.startupCodes.knownStartupCodes();c.add('startup:ordered-codes','knownStartupCodes',[],()=>codes);c.add('startup:success','STARTUP_SUCCESS_CODES',[],()=>[...m.startupCodes.STARTUP_SUCCESS_CODES]);
 for(const code of [...codes,'0000','Z999','','i902'])c.add(`code:${code}`,'startupCode',[code],([v])=>({meaning:m.startupCodes.startupCodeMeaning(v),known:m.startupCodes.isKnownStartupCode(v),success:m.startupCodes.STARTUP_SUCCESS_CODES.has(v)}));
 for(const code of ['constructor','toString','__proto__','hasOwnProperty',null,0,{},[]])c.add(`code:prototype:${c.cases.length}`,'startup_js',[code],([v])=>{const result=m.startupCodes.startupCodeMeaning(v);return {known:m.startupCodes.isKnownStartupCode(v),meaning_type:typeof result,...(typeof result==='string'?{meaning:result}:{})};},jsOnly);
 return {cases:c.cases};
}

/** All bytes plus signed cursor/geometry and every startup truncation use original compiled paths. */
export function nvtStartupCases(m){
 const c=collector();
 for(let b=0;b<256;b++)for(const pos of [0,3,79,1919,-1,-81])c.add(`nvt:${b}:${pos}`,'nvt',{bytes:[b],pos,cols:80,rows:24},a=>{const cursor={pos:a.pos};const bytes=m.nvt.nvtTextToWtd(Uint8Array.from(a.bytes),cursor,a.cols,a.rows);return {bytes:[...bytes],cursor:cursor.pos};});
 for(const [cols,rows] of [[1,1],[2,2],[132,27],[255,255],[0,24],[80,0],[-1,1],[1.5,2]])for(const pos of [-2147483648,-1,0,2147483647])c.add(`nvt:geometry:${cols}:${rows}:${pos}`,'nvt',{bytes:cols>0&&rows>0?[65,5,8,10,11,12,13,255]:[65,8,10,11,12,13,255],pos,cols,rows},a=>{const cursor={pos:a.pos};return {bytes:[...m.nvt.nvtTextToWtd(Uint8Array.from(a.bytes),cursor,a.cols,a.rows)],cursor:cursor.pos};},cols>0&&rows>0&&Number.isInteger(cols)?original:Number.isInteger(cols)&&Number.isInteger(rows)&&cols>=0&&rows>=0?correction:jsOnly,cols===0||rows===0?'nvt-geometry':undefined);
 c.add('nvt:sequence','nvt_sequence',[[65,66],[13,10],[8],[5],[]],chunks=>{const cursor={pos:0};return chunks.map(bytes=>({bytes:[...m.nvt.nvtTextToWtd(Uint8Array.from(bytes),cursor,80,24)],cursor:cursor.pos}));});
 const encode=s=>[...m.codec.codecForCcsid(37).encode(s).bytes];
 const codes=[...m.startupCodes.knownStartupCodes(),'0004','Z999','i902','ABCD'];
 for(const code of codes){const bytes=[...Array(15).fill(0),...encode(code),...encode(' SYS$').concat([0,64,0]),...encode(' DEV$').concat([64,0,64,0,64])];bytes[6]=4;for(const length of new Set([18,19,20,26,27,36,37,38,bytes.length]))c.add(`startup:${code}:${length}`,'parseStartupResponse',bytes.slice(0,length),a=>m.startup.parseStartupResponse(Uint8Array.from(a)));}
 for(let cut=0;cut<=37;cut++){const bytes=Array(37).fill(64);bytes[6]=4;bytes.splice(15,4,...encode('I902'));c.add(`startup:all-trunc:${cut}`,'parseStartupResponse',bytes.slice(0,cut),a=>m.startup.parseStartupResponse(Uint8Array.from(a)));}
 for(const header of [0,1,4,5,255]){const data=Array(6+header+27).fill(64);data[6]=header;data.splice(6+header+5,4,...encode('I902'));c.add(`startup:header:${header}`,'parseStartupResponse',data,a=>m.startup.parseStartupResponse(Uint8Array.from(a)));}
 for(let b=0;b<256;b++){const data=Array(37).fill(64);data[6]=4;data.splice(15,4,...encode('I902'));data[19]=b;data[27]=b;c.add(`startup:name-byte:${b}`,'parseStartupResponse',data,a=>m.startup.parseStartupResponse(Uint8Array.from(a)));}
 return {cases:c.cases};
}

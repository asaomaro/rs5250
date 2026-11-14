/** Ordered logs observe the original callbacks, including legacy close/reentry behavior. */
import {tagged,observe,OracleFailure} from './values.mjs';
import {collector,project,original,correction,jsOnly} from './pure-cases.mjs';
const IAC=255,SB=250,SE=240,EOR=239,DO=253,WILL=251;
const ascii=s=>[...s].map(c=>c.charCodeAt(0));
const sub=payload=>[IAC,SB,...payload.flatMap(b=>b===IAC?[IAC,IAC]:[b]),IAC,SE];
const tt=sub([24,1]);
const seed=[0,1,2,3,255,5,6,7];
const env=seedBytes=>sub([39,1,3,...ascii('IBMRSEED'),...seedBytes,0,3]);
const ready=()=>({clientSeed:Uint8Array.from([0,1,2,3,255,5,6,7]),substitute:Uint8Array.from([255,0,1,2,3,90])});
const prefix=[IAC,DO,0,IAC,WILL,0];
const tick=()=>new Promise(resolve=>setImmediate(resolve));

/** Every original operation is caught separately; serialization remains outside original catches. */
async function run(TelnetLayer, input){
 const events=[],pending=[],unhandled=[];let step=-1,closed=false,reentered=false;let dataFn,closeFn,errorFn;
 const log=(kind,extra={})=>events.push({step,kind,...extra});
 const rejection=error=>unhandled.push({name:error?.name??'unknown',message:error?.message??'unknown'});
 process.on('unhandledRejection',rejection);
 const transport={
  onData(fn){dataFn=fn;},onClose(fn){closeFn=fn;},onError(fn){errorFn=fn;},
  send(bytes){log('send',{bytes:[...bytes]});if(input.sendFail||closed&&input.throwWhenClosed)throw new Error('synthetic send failure');if(input.reentry==='send'&&!reentered){reentered=true;log('reentry');dataFn(Uint8Array.from(input.nested??[90,IAC,EOR]));}},
  close(){log('transport-close');closed=true;if(input.notifyOnClose)closeFn?.('synthetic-close');},
 };
 const options={terminalType:'IBM-3179-2',...input.options};
 if(input.auth)options.passwordSubstitute=serverSeed=>{
  log('auth-request',{seed:[...serverSeed]});
  if(input.auth==='throw')throw new Error('synthetic auth throw');
  return new Promise((resolve,reject)=>pending.push({resolve,reject}));
 };
 const engine=new TelnetLayer(transport,options);
 if(!input.noCloseHandler)engine.onClose(reason=>log('close',{reason}));
 engine.onError(error=>log('error',{name:error.name,message:error.message}));
 const handler=(kind,bytes)=>{log(kind,{bytes:[...bytes]});if(input.reentry===kind&&!reentered){reentered=true;log('reentry');dataFn(Uint8Array.from(input.nested??[90,IAC,EOR]));}if(input.handlerClose===kind)engine.close();if(input.handlerThrow===kind)throw new Error('synthetic handler throw');};
 if(!input.noHandlers){engine.onRecord(bytes=>handler('record',bytes));engine.onNvtText(bytes=>handler('nvt',bytes));}
 const results=[];
 try{
  for(const [index,operation] of input.operations.entries()){
   step=index;
   if(!['feed','send','close','remote-close','error','resolve','reject','handlers'].includes(operation.op))throw new OracleFailure('unknown operation');
   if(operation.op==='resolve'||operation.op==='reject'){
    const next=pending.shift();if(!next)throw new OracleFailure('missing pending auth');
    if(operation.op==='resolve')next.resolve(ready());else next.reject(new Error('synthetic-reject'));
   }
   results.push({step,outcome:observe(()=>{
    switch(operation.op){
     case 'feed':dataFn(Uint8Array.from(operation.bytes));break;
     case 'send':engine.sendRecord(Uint8Array.from(operation.bytes));break;
     case 'close':engine.close();break;
     case 'remote-close':closed=true;closeFn?.('synthetic-remote');break;
     case 'error':errorFn?.(new Error('synthetic-error'));break;
     case 'resolve':case 'reject':break;
     case 'handlers':engine.onRecord(bytes=>log('replacement-record',{bytes:[...bytes]}));engine.onNvtText(bytes=>log('replacement-nvt',{bytes:[...bytes]}));break;
     default:throw new OracleFailure('unknown operation');
    }
    return {deviceName:engine.deviceName,canRetry:engine.canRetryDeviceName()};
   })});
   await tick();await tick();
  }
  return {events,results,unhandled,pending:pending.length};
 }finally{process.removeListener('unhandledRejection',rejection);}
}

/** Feed segmentation is data, including intentionally different pre-negotiation outcomes. */
export async function telnetCases(m){
 const cases=[];
 const add=async(id,input,scope=original,group)=>{if(scope===correction&&!group)throw new OracleFailure('missing correction group');cases.push({id,scope,...(group?{correction_group:group}:{}),operation:'telnet_sequence',args:tagged(input),outcome:{ok:tagged(await run(m.telnet.TelnetLayer,input))}});};
 const feed=bytes=>({op:'feed',bytes});
 for(let option=0;option<256;option++)for(const command of [DO,WILL,252,254])await add(`option:${command}:${option}`,{operations:[feed([IAC,command,option])]},option===1?correction:original,option===1?'option-duplex':undefined);
 for(let b=0;b<256;b++){
  await add(`command:${b}`,{operations:[feed(prefix),feed([65,IAC,b,66,IAC,EOR])]},[239,250,251,252,253,254,255].includes(b)?original:correction,'sb-control');
  await add(`send-byte:${b}`,{operations:[{op:'send',bytes:[b]}]});
  await add(`sb-command:${b}`,{operations:[feed(prefix),feed([IAC,SB,24,1,IAC,b,90,IAC,SE,65,IAC,EOR])]},b===SE||b===IAC?original:correction,b===SE||b===IAC?undefined:'sb-control');
 }
 const vectors=[
  ['record',[0,1,255,255,2,IAC,EOR,3,IAC,EOR],true,original],
  ['tt',tt,false,original],['env',env(seed),false,original],
  ['sb-escaped',sub([45,1,255,2]).concat([65,IAC,EOR]),true,original],
  ['sb-invalid',[IAC,SB,24,1,IAC,241,65,IAC,SE,66,IAC,EOR],true,correction,'sb-control'],
  ['sb-option',[IAC,SB,24,1,IAC,DO,3,IAC,SE,65,IAC,EOR],true,correction,'sb-control'],
  ['pre-neg-eor',[65,66,IAC,EOR],false,correction,'pre-neg-eor'],
  ['half-binary',[IAC,DO,0,65,IAC,EOR],false,correction,'option-duplex'],
  ['sticky',[...prefix,65,IAC,254,0,IAC,252,0,66,IAC,EOR],false,correction,'option-duplex'],
 ];
 for(const [id,bytes,normal,scope,group] of vectors){
  const initial=normal?[feed(prefix)]:[];
  await add(`${id}:whole`,{operations:[...initial,feed(bytes)]},scope,group);
  await add(`${id}:byte`,{operations:[...initial,...bytes.map(b=>feed([b]))]},scope,group);
  for(let cut=0;cut<=bytes.length;cut++){
   await add(`${id}:cut:${cut}`,{operations:[...initial,feed(bytes.slice(0,cut)),feed(bytes.slice(cut))]},scope,group);
   await add(`${id}:eof:${cut}`,{operations:[...initial,feed(bytes.slice(0,cut)),{op:'close'}]},scope,group);
  }
 }
 for(const commands of [[DO,DO,WILL,WILL],[DO,WILL,254,252,DO,WILL]])for(const option of [0,3,24,25,39])await add(`option-state:${option}:${commands.join('-')}`,{operations:commands.map(command=>feed([IAC,command,option])).concat([feed([65,IAC,EOR])])},correction,'option-duplex');
 const baseOptions={user:' SYNTH ',password:'fake-password ',deviceName:'D='};
 for(const auth of ['resolve','reject','missing','throw','chain']){
  const operations=[feed(auth==='missing'?sub([39,1,0,3]):env(seed).concat(tt)),feed([IAC,DO,3])];
  if(auth==='chain')operations.push(feed(env(seed)),{op:'resolve'},{op:'reject'});
  else if(auth!=='missing'&&auth!=='throw')operations.push({op:auth});
  operations.push(feed(prefix),feed([65,IAC,EOR]));
  await add(`auth:${auth}`,{auth:auth==='throw'?'throw':'controlled',options:baseOptions,operations},auth==='throw'?jsOnly:auth==='missing'?correction:original,auth==='missing'?'auth-missing-seed':undefined);
 }
 for(let n=0;n<=8;n++)await add(`auth:seed-length:${n}`,{auth:'controlled',options:baseOptions,operations:[feed(sub([39,1,3,...ascii('IBMRSEED'),...seed.slice(0,n)])),...(n===8?[{op:'resolve'}]:[]),feed(tt)]},n<8?correction:original,n<8?'auth-missing-seed':undefined);
 const authBytes=env(seed).concat(tt);
 for(let cut=0;cut<=authBytes.length;cut++)await add(`auth:cut:${cut}`,{auth:'controlled',options:baseOptions,operations:[feed(authBytes.slice(0,cut)),feed(authBytes.slice(cut)),feed([IAC,DO,3]),{op:'resolve'}]});
 await add('auth:byte',{auth:'controlled',options:baseOptions,operations:[...authBytes.map(b=>feed([b])),{op:'resolve'}]});
 for(const completion of ['resolve','reject'])for(const close of ['close','remote-close'])await add(`auth:${close}:${completion}`,{auth:'controlled',options:baseOptions,throwWhenClosed:true,operations:[feed(env(seed).concat(tt)),feed([...prefix,65,IAC,EOR]),{op:close},{op:completion},feed([66,IAC,EOR])]},correction,'close-auth');
 for(const mode of ['send','record','nvt'])await add(`reentry:${mode}`,{reentry:mode,nested:[90,IAC,EOR],operations:[...(mode==='nvt'?[]:[feed(prefix)]),feed(mode==='send'?tt.concat([65,IAC,EOR]):[65,IAC,EOR,66,IAC,EOR])]},mode==='nvt'?correction:jsOnly,mode==='nvt'?'nvt-reentrant':undefined);
 for(const mode of ['record','nvt'])for(const action of ['handlerClose','handlerThrow'])await add(`${action}:${mode}`,{[action]:mode,operations:[...(mode==='nvt'?[]:[feed(prefix)]),feed([65,IAC,EOR,66,IAC,EOR]),feed([67,IAC,EOR])]},action==='handlerClose'?correction:jsOnly,action==='handlerClose'?'close-auth':undefined);
 for(const config of [{},{noCloseHandler:true},{sendFail:true}])await add(`close-send:${cases.length}`,{...config,throwWhenClosed:true,operations:[{op:'remote-close'},feed(tt),feed(prefix),feed([65,IAC,EOR]),{op:'send',bytes:[255]},{op:'error'}]},correction,'close-auth');
 await add('negotiation:send-fails',{sendFail:true,operations:[feed(tt),feed(prefix),feed(tt),feed([65,IAC,EOR]),{op:'send',bytes:[90]}]},correction,'close-auth');
 await add('auth:finish-send-fails',{sendFail:true,auth:'controlled',options:baseOptions,operations:[feed(env(seed)),feed(tt.concat([...prefix,65,IAC,EOR])),{op:'resolve'},feed(tt)]},correction,'close-auth');
 await add('handlers:late-replacement',{noHandlers:true,operations:[feed(prefix),feed([65,IAC,EOR]),{op:'handlers'},feed([66,IAC,EOR])]},jsOnly);
 for(const length of [0,1,1024,65535,65536])await add(`incomplete:${length}`,{operations:[feed(prefix),feed(Array(length).fill(90)),{op:'close'}]},length>65535?correction:original,length>65535?'limits':undefined);
 return {cases};
}

/** Direct answerEnvSend keeps provider evaluation counts independent of emitted bytes. */
export function environmentCases(m){
 const c=collector(),table=[{name:'DEVNAME',value:[68,48]},{name:'X',value:[0,1,2,3,255]},{name:'X',value:[90]},{name:'IBMRSEED',value:[1,2,3]}];
 const requests=[[],[0],[3],[0,...ascii('USER')],[0,...ascii('UNKNOWN')],[3,...ascii('DEVNAME')],[3,...ascii('DEVNAME_EXTRA')],[3,...ascii('X'),3,...ascii('X')],[3,3,...ascii('DEVNAME')],[2,1,255],[3,...ascii('UNKNOWN')]];
 for(let n=0;n<=8;n++)requests.push([3,...ascii('IBMRSEED'),...seed.slice(0,n),0,3]);
 for(const request of requests)for(const user of [undefined,ascii('SYNTH')])c.add(`answer:${c.cases.length}`,'answerEnvSend',{request,table,user},a=>{const evaluated=[];const entries=a.table.map((entry,index)=>({name:entry.name,value:()=>{evaluated.push(index);return entry.value;}}));return {bytes:m.telnet.answerEnvSend(Uint8Array.from([39,1,...a.request]),entries,a.user),evaluated};});
 const envRequests=[sub([39,1,3]),env(seed),sub([39,1,3,...ascii('DEVNAME'),3,...ascii('DEVNAME')])];
 const options=[{}, {deviceName:'D=',kbdType:'SYN',codePage:37,charSet:697}, {user:'u',password:'p'}, {user:'u'}, {password:'p'}, {user:' ',password:'p'}, {user:'u',password:' '}, {user:'x'.repeat(10),password:'p'.repeat(128)}, {user:'x'.repeat(11),password:'p'}, {user:'u',password:'p'.repeat(129)}, {user:'\u0001u\u0000 ',password:'p\u0001 '}, {user:'\u3000u\u3000',password:'p'}, {associatedPrinter:' p😀\u01ff '}, {terminalType:'T😀\u01ff',deviceName:'D😀',kbdType:'K😀',userVars:[{name:'V😀',value:'😀\u0000\u01ff'}]}, {userVars:[{name:'X'},{name:'Y',value:''},{name:'Z',raw:[2,0,255],value:'ignored'},{name:'X',value:'second'}],sendConfRec:false}];
 // These cases use the same ordered runner as telnet cases; collection remains async at caller.
 return {direct:c.cases,options,requests:envRequests};
}
export async function environmentWireCases(m){const data=environmentCases(m),cases=data.direct;for(const options of data.options)for(const request of data.requests){const unicode=JSON.stringify(options).includes('😀');cases.push({id:`environment-wire:${cases.length}`,scope:unicode?correction:original,...(unicode?{correction_group:'utf16-wire'}:{}),operation:'telnet_sequence',args:tagged({options,operations:[{op:'feed',bytes:request}]}),outcome:{ok:tagged(await run(m.telnet.TelnetLayer,{options,operations:[{op:'feed',bytes:request}]}))}});}return {cases};}

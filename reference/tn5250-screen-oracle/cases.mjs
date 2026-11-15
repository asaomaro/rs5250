/** Synthetic calls only. Primary source verification and actual ACS observations belong to root. */
import {tagged,restore,text,units,OracleFailure} from '../tn5250-wire-oracle/values.mjs';
const replay='original_replay',intentional='intentional_correction',js='js_observation';
const cell=(value=' ',over={})=>({char:value,kind:'sbcs',color:'green',reverse:false,underline:false,blink:false,columnSeparator:false,nonDisplay:false,...over});
const field=(index,row,col,length=4,over={})=>({index,row,col,length,protected:false,hidden:false,numeric:false,mdt:false,value:'',...over});
const snapshot=(rows=24,cols=80,fields=[],cells=[])=>({sessionId:'synthetic',rows,cols,cursor:{row:1,col:1},keyboardLocked:false,cells,fields});
const codePoints=[0,9,32,65,0xd7ff,0xd800,0xdbff,0xdc00,0xdc1f,0xdc20,0xdc3f,0xdc40,0xdcff,0xdd00,0xdfff,0xe000,0xe0ff,0xf6ff,0xf700,0xf7ff,0xf800,0xffff,0x10000,0x2000b,0xf0000,0xf0001,0xf00ff,0xf0100,0xf01ff,0xf0200,0x100000,0x10d800,0x10dc00,0x10ffff];

/** Every screen/types member is represented; variants also exercise every closed union. */
function fullSnapshot(variant){
 const flag=variant%2===1;
 const c=cell(variant===2?'':variant===4?' ':variant===5?' ':variant===6?' ':'X',{
  kind:['sbcs','dbcs-lead','dbcs-tail','unmappable','so','si','attr'][variant],
  color:['green','white','red','turquoise','yellow','pink','blue'][variant],
  reverse:flag,underline:flag,blink:flag,columnSeparator:flag,rawByte:193,dead:true,keep:true,
 });
 const f=field(1,1,2,4,{numeric:flag,mdt:flag,adjust:['right-zero','right-blank','mandatory-fill'][variant%3],signedNumeric:flag,digitsOnly:flag,alphaOnly:flag,keyboardInhibited:flag,monocase:flag,fieldExitRequired:flag,autoEnter:flag,mandatoryEnter:flag,dupEnable:flag,dbcsType:['only','pure','either','open'][variant%4],eitherDbcsOn:flag,selfCheck:variant%2?'mod10':'mod11',dbcsContent:flag,continued:['first','middle','last'][variant%3],cursorProgression:1,wordWrap:flag,value:'SYNTHETIC'});
 const choice={index:1,text:'Choice',selected:flag,available:!flag,numericChar:49,aid:241};
 const selection={id:1,row:1,col:1,kind:['radio','checkbox','pushbutton','menu'][variant%4],fieldType:17,multiple:flag,choices:[choice]};
 const title={text:'Title',align:['center','left','right'][variant%3],footer:flag,cba:32};
 const chars={ulbc:'1',tbc:'2',urbc:'3',lbc:'4',rbc:'5',llbc:'6',bbc:'7',lrbc:'8'};
 const window={id:1,row:1,col:1,width:3,height:2,title,restrictCursor:flag,current:flag,pulldown:flag,border:{cba:36,chars}};
 const grid={id:1,minorType:4,row:1,col:1,width:3,height:2,lineStyle:2,color:40,value1:1,value2:2,holes:[{row:1,col:1,width:1,height:1}]};
 const bar={id:1,row:1,col:1,horizontal:flag,total:20,sliderPos:1,size:3};
 return {...snapshot(24,80,[f],[[c]]),keyboardLocked:flag,systemMessage:'Synthetic message',systemMessageSeq:7,systemMessageArea:{row:24,col:1,width:80},messageWaiting:flag,sysReqLine:flag,caKeys:[1,24],cursorInputOnly:flag,home:{row:1,col:2},gui:{selectionFields:[selection],windows:[window],scrollBars:[bar],gridLines:[grid]},lastWrite:{rect:{row1:1,row2:2,col1:1,col2:3},cleared:flag,restored:flag,cells:5}};
}

/** Catch only original exceptions; projection/tag/restore failures abort the entire collection. */
function collector(){
 const cases=[];
 return {cases,add(id,operation,args,call,scope=replay,correction_group){
  let encoded,decoded;
  try{encoded=tagged(args);decoded=restore(encoded);}catch(error){throw new OracleFailure('input serialization',{cause:error});}
  let output,error;
  try{output=call(decoded);}catch(caught){if(caught instanceof OracleFailure||!(caught instanceof Error))throw caught;error=caught;}
  if(error?.candidates!==undefined&&scope===replay){scope=intentional;correction_group='diagnostic-redaction';}
  let outcome;
  try{
   outcome=error?{error:{name:units(error.name),message:units(error.message),code:tagged(error.code),...(error.candidates===undefined?{}:{candidates:tagged(error.candidates)})}}:{ok:tagged(output)};
  }catch(caught){throw new OracleFailure('result serialization',{cause:caught});}
  cases.push({id,scope,...(correction_group?{correction_group}:{}),operation,args:encoded,outcome});
 }};
}

/** Store source models once, and derive returned-field identity from the actual input array. */
export function collectCases(m){
 const groups=Object.fromEntries(['attributes','sentinels','positions','navigation','search','validation','columns'].map(k=>[k,collector()]));
 const models={};
 const save=(id,s)=>{models[id]=tagged(s);return id;};
 const owned=(label,call)=>{try{return call();}catch(error){if(error instanceof OracleFailure)throw error;throw new OracleFailure(label,{cause:error});}};
 const load=id=>owned('model restore',()=>{if(!Object.hasOwn(models,id))throw new OracleFailure('missing model');return restore(models[id]);});
 const ref=(s,f)=>owned('field projection',()=>{if(f===undefined)return undefined;const index=s.fields.indexOf(f);if(index<0)throw new OracleFailure('foreign field reference');return index;});
 const columnCells=bits=>owned('column input',()=>bits.map(row=>row.map(on=>cell(' ',{columnSeparator:on}))));
 const attr=groups.attributes;
 for(let byte=0;byte<256;byte++)attr.add(`byte:${byte}`,'decode_attribute',{byte},a=>m.attr.decodeAttribute(a.byte));
 for(const byte of [-1,0.5,256,65536,NaN,Infinity,-Infinity,-0])attr.add(`js:${attr.cases.length}`,'decode_attribute',{byte},a=>m.attr.decodeAttribute(a.byte),js);
 attr.add('identity','attribute_identity',{},()=>({same_default:m.attr.decodeAttribute(0)===m.attr.DEFAULT_ATTR,same_entry:m.attr.decodeAttribute(32)===m.attr.decodeAttribute(32)}),js);
 const sent=groups.sentinels;
 for(let byte=0;byte<256;byte++){
  sent.add(`byte:${byte}`,'sentinel_byte',{byte},a=>{
   const r=m.sentinel.rawSentinel(a.byte),v=m.sentinel.attrSentinel(a.byte);
   return [r,v,m.sentinel.isRawSentinel(r),m.sentinel.isAttrSentinel(r),m.sentinel.sentinelByte(r),m.sentinel.attrSentinelByte(r)];
  });
  sent.add(`keep:${byte}`,'keep_markers',{index:byte},a=>{const n=m.sentinel.keepNarrow(a.index),w=m.sentinel.keepWide(a.index);return [n,w,m.sentinel.keepIndex(n),m.sentinel.keepIndex(w)];});
  sent.add(`strip:${byte}`,'strip_sentinels',{value:'A'+m.sentinel.rawSentinel(byte)+'\ud840\udc0b\ue000B'},a=>m.sentinel.stripSentinels(a.value));
 }
 for(const point of codePoints){
  const value=String.fromCodePoint(point);
  sent.add(`point:${point}`,'point_helpers',{value},a=>[m.sentinel.isRawSentinel(a.value),m.sentinel.isAttrSentinel(a.value),m.sentinel.isSplitLead(a.value),m.sentinel.isSplitTail(a.value),m.sentinel.keepIndex(a.value),m.sentinel.splitLead(a.value)]);
  if(point<=0xffff)sent.add(`split:${point}`,'split_roundtrip',{value},a=>{const carrier=m.sentinel.splitLead(a.value);return [carrier,m.sentinel.isSplitLead(carrier),m.sentinel.splitLeadChar(carrier)];});
 }
 for(const value of ['',text([0xd800,0xdc00]),text([0xd800,65,0xdc00]),'A\ue000\uf700'+m.sentinel.SPLIT_TAIL,'\udc00\udc20\udcff','\ud840\udc0b\udcff'])sent.add(`mixed:${sent.cases.length}`,'strip_sentinels',{value},a=>m.sentinel.stripSentinels(a.value));
 sent.add('tail','split_tail',{},()=>m.sentinel.SPLIT_TAIL);
 for(const value of ['', 'A', '\ue000', '😀'])for(const operation of ['sentinelByte','attrSentinelByte','splitLeadChar'])sent.add(`invalid:${sent.cases.length}`,operation,{value},a=>m.sentinel[operation](a.value),js);
 for(const value of [-1,256,0.5,NaN,Infinity,-0])for(const operation of ['rawSentinel','attrSentinel','keepNarrow','keepWide'])sent.add(`number:${sent.cases.length}`,operation,{value},a=>m.sentinel[operation](a.value),js);
 const positions=groups.positions;
 for(const size of [{rows:24,cols:80},{rows:27,cols:132},{rows:1,cols:1},{rows:2,cols:5},{rows:3,cols:7}]){
  const len=size.rows*size.cols,key=`${size.rows}x${size.cols}`;
  positions.add(`length:${key}`,'screen_length',{size},a=>m.search.screenLength(a.size));
  for(const pos of [...new Set([0,1,2,size.cols-1,size.cols,size.cols+1,len-1,len,len+1])])positions.add(`pos:${key}:${pos}`,'pos_to_row_col',{size,pos},a=>m.search.posToRowCol(a.pos,a.size));
  for(const row of new Set([0,1,size.rows,size.rows+1]))for(const col of new Set([0,1,size.cols,size.cols+1]))positions.add(`rc:${key}:${row}:${col}`,'row_col_to_pos',{size,row,col},a=>m.search.rowColToPos(a.row,a.col,a.size));
 }
 for(const size of [{rows:0,cols:80},{rows:24,cols:0}])positions.add(`zero:${positions.cases.length}`,'screen_length',{size},a=>m.search.screenLength(a.size),intentional,'geometry-safety');
 for(const value of [-1,-0,0.5,NaN,Infinity,-Infinity])positions.add(`js:${positions.cases.length}`,'pos_to_row_col',{size:{rows:24,cols:80},pos:value},a=>m.search.posToRowCol(a.pos,a.size),js);
 const nav=groups.navigation,navModels=[];
 for(let k=0;k<8;k++){
  const fields=[9,29,49,69,89].map((p,i)=>field(i+1,Math.floor(p/80)+1,p%80+1,4,{protected:(k===1&&i===1)||(k===4&&i===4),...(k>=3&&i>=1&&i<=3?{continued:['first','middle','last'][i-1]}:{})}));
  if(k>=2)fields[0].cursorProgression=3;
  if(k===5||k===6)fields[0].cursorProgression=5;
  if(k===6)fields[4].cursorProgression=1;
  if(k===7){fields[0].cursorProgression=0;fields.reverse();}
  navModels.push(save(`acs_nav_${k}`,snapshot(24,80,fields)));
 }
 for(const kind of ['only','pure','either','open']){
  const row=Array.from({length:15},()=>cell());row[9]=cell(' ',{kind:'so'});row[14]=cell(' ',{kind:'si'});
  navModels.push(save(`acs_so_${kind}`,snapshot(24,80,[field(1,1,10,6,{dbcsType:kind}),field(2,1,30,6)],[row])));
 }
 navModels.push(save('empty',snapshot()),save('protected',snapshot(24,80,[field(1,1,10,3,{protected:true})])),save('duplicate_index',snapshot(24,80,[field(2,1,20),field(2,1,10)])),save('duplicate_position',snapshot(24,80,[field(1,1,10),field(2,1,10)])),save('flags_not_bypass',snapshot(24,80,[field(1,1,10,4,{keyboardInhibited:true,hidden:true}),field(2,1,30,4,{continued:'middle'})])));
 for(const model of navModels){
  const s=load(model),full=model.startsWith('acs_');
  const ps=full?Array.from({length:1922},(_,i)=>i):[0,1,9,10,11,14,19,20,29,30,31,34,90,1920,1921];
  for(const pos of ps)nav.add(`${model}:at:${pos}`,'navigation_at',{model,pos},a=>{const s=load(a.model);return [ref(s,m.search.fieldAt(s,a.pos)),ref(s,m.search.nextInputField(s,a.pos)),ref(s,m.search.prevInputField(s,a.pos)),m.search.tabPosition(s,a.pos),m.search.backtabPosition(s,a.pos)];});
  for(let n=0;n<=s.fields.length+3;n++)nav.add(`${model}:progression:${n}`,'progression_at',{model,n},a=>{const s=load(a.model);return [ref(s,m.search.progressionTarget(s.fields,a.n)),m.search.progressionStuck(s.fields,a.n)];});
  for(let i=0;i<s.fields.length;i++){
   nav.add(`${model}:field:${i}`,'field_info',{model,field:i},a=>{const s=load(a.model),f=s.fields[a.field];return [m.search.fieldId(f),m.search.fieldStart(f,s),m.search.isInputField(f),m.search.progressionNumberOf(s.fields,f),ref(s,m.search.fieldById(s,m.search.fieldId(f)))];});
  }
  for(const id of ['','missing','f1c10','f1c30','f1c010','f01c10','f0c0','f1c10\udc00'])nav.add(`${model}:id:${nav.cases.length}`,'field_by_id',{model,id},a=>{const s=load(a.model);return ref(s,m.search.fieldById(s,a.id));});
 }
 nav.result_projection={navigation_at:['fieldAt input index','nextInput input index','prevInput input index','tabPosition','backtabPosition'],progression_at:['target input index','stuck'],field_info:['id','start','isInput','progressionNumber','fieldById input index']};
 const search=groups.search;
 const fromLines=(lines,cols,fields)=>snapshot(lines.length,cols,fields,lines.map(line=>Array.from({length:cols},(_,i)=>cell(line[i]??' '))));
 const searchModels=[
  ...Array.from({length:7},(_,variant)=>save(`all_members_${variant}`,fullSnapshot(variant))),
  save('text_empty',snapshot(2,8)),
  save('labels',fromLines(['Name:   ','Name:   ','Other   '],8,[field(1,1,7,2),field(2,2,7,2),field(3,3,7,2,{protected:true})])),
  save('overlap',fromLines(['AAAA    ','AA AA   '],8,[field(1,1,6,2),field(2,2,6,2)])),
  save('row_duplicates',fromLines(['ID X    ','ID X    '],8,[field(1,1,6,1),field(2,1,8,1),field(3,2,6,1)])),
  save('partial',snapshot(3,5,[field(1,1,4,1)],[[],[cell('A'),cell('')]])),
  save('utf16',snapshot(2,4,[field(1,1,4,1),field(2,2,3,1)],[[cell('😀'),cell(''),cell('A'),cell('\udc00')],[cell('AB'),cell('日'),cell(''),cell('\ud840\udc0b')]])),
  save('masked',snapshot(1,5,[field(1,1,2,4,{hidden:true})],[[cell(),cell(' ',{nonDisplay:true,keep:true}),cell('',{kind:'dbcs-tail',nonDisplay:true}),cell(' ',{kind:'so',nonDisplay:true}),cell(' ',{kind:'si',nonDisplay:true})]]))
 ];
 for(const model of searchModels){
  search.add(`${model}:text`,'screen_text',{model},a=>m.search.screenText(load(a.model)));
  for(const query of ['','A','AA','AAA','Name:','ID','X','  ','   ',' A','😀','\udc00','\ud840','\udc0b','A\udc00','AB','日','    N']){
   search.add(`${model}:find:${search.cases.length}`,'find_all_text',{model,query},a=>m.search.findAllText(load(a.model),a.query));
   for(const col of [undefined,6,8,0])search.add(`${model}:row:${search.cases.length}`,'field_in_row_with',{model,query,...(col===undefined?{}:{col})},a=>{const s=load(a.model);return ref(s,m.search.fieldInRowWith(s,a.query,{...(Object.hasOwn(a,'col')?{col:a.col}:{})}));});
  }
  for(const label of ['','Name:','A','AA','ID','X','Other','日','😀'])for(const narrow of [{},{rows:[1,1]},{rows:[2,3]},{cols:[1,3]},{rows:[1,2],cols:[1,5]},{rows:[3,1]},{cols:[8,0]}])search.add(`${model}:label:${search.cases.length}`,'field_after_label',{model,label,narrow},a=>{const s=load(a.model);return ref(s,m.search.fieldAfterLabel(s,a.label,a.narrow));});
 }
 // Retain old results for models that the new explicit public privacy boundary rejects.
 for(const [id,s]of [['private_field',snapshot(1,2,[field(1,1,1,2,{hidden:true,value:'SYNTHETIC'})])],['private_cell',snapshot(1,2,[],[[cell('X',{nonDisplay:true,rawByte:193})]])]]){
  save(id,s);search.add(`${id}:privacy`,'screen_text',{model:id},a=>m.search.screenText(load(a.model)),intentional,'snapshot-privacy');
 }
 const validation=groups.validation;
 const validationValues=['','0','00','1','12',' 12 ','1 2','12.3','-1,+.','ABC','AB1','abc','é','Ａ','ａ','１','١','日本','A日本','😀','\ud840\udc0b','\udc00','\udc1c','\udc20','\ud800','\0','A\0B','\t12\t','\u00a012\ufeff',m.sentinel.SPLIT_TAIL,m.sentinel.splitLead('日'),m.sentinel.keepNarrow(1),m.sentinel.keepWide(1)];
 for(const ccsid of [37,290,930,939,1399])for(const shift of [0x0000,0x0100,0x0200,0x0300,0x0400,0x0500,0x0600,0x0700])for(const dbcsType of [undefined,'only','pure','either','open'])for(const value of validationValues){
  const args={ccsid,ffw:0x4000|shift,...(dbcsType===undefined?{}:{dbcsType}),value,current:''};
  // Non-ASCII classifications may intentionally widen; the manifest retains each old outcome.
  const widened=shift===0x0100||shift===0x0300||shift===0x0500||shift===0x0700;
  const hasUnicode=[...value].some(ch=>ch.codePointAt(0)>127&&!m.sentinel.isRawSentinel(ch)&&!m.sentinel.isSplitTail(ch));
  validation.add(`content:${validation.cases.length}`,'validate_field_content',args,a=>m.validation.validateFieldContent(a.value,{ffw:a.ffw,...(a.dbcsType===undefined?{}:{dbcsType:a.dbcsType})},m.codec.codecForCcsid(a.ccsid),a.current),widened&&hasUnicode?intentional:replay,widened&&hasUnicode?'unicode-shift-class':undefined);
 }
 for(const ccsid of [37,939])for(const [ffw,value,current]of [[0x4300,'$1,2','9$9'],[0x4500,'1 2',' '],[0x4100,'AB1','1'],[0x4100,'AB2','1'],[0x4300,'日本','日本'],[0x4000,'日本','日本'],[0x4000,'SYNTHETIC😀','']])for(const at of [undefined,{row:3,col:10}])validation.add(`current:${validation.cases.length}`,'validate_field_content',{ccsid,ffw,value,current,...(at?{at}:{})},a=>m.validation.validateFieldContent(a.value,{ffw:a.ffw},m.codec.codecForCcsid(a.ccsid),a.current,a.at));
 for(const dbcsType of [undefined,'only','pure','either','open'])validation.add(`dbcs:${dbcsType}`,'is_dbcs_only',{...(dbcsType===undefined?{}:{dbcsType})},a=>m.validation.isDbcsOnly(a.dbcsType));
 for(const kind of ['mod10','mod11']){
  for(let i=0;i<1000;i++)validation.add(`${kind}:digits:${i}`,'self_check_digit_ok',{value:String(i).padStart(3,'0'),kind},a=>m.validation.selfCheckDigitOk(a.value,a.kind));
  for(const value of ['','0','00','0000',' 12 ','\u200212','１２','AB','P0','\udc00\udcff','\ud800\udc00','\0\0','\ufeff12\u00a0'])validation.add(`${kind}:edge:${validation.cases.length}`,'self_check_digit_ok',{value,kind},a=>m.validation.selfCheckDigitOk(a.value,a.kind));
 }
 const columns=groups.columns;
 for(let length=0;length<=8;length++)for(let mask=0;mask<(1<<length);mask++)columns.add(`bits:${length}:${mask}`,'column_separator_runs',{bits:[Array.from({length},(_,i)=>!!(mask&(1<<i)))]},a=>m.columns.columnSeparatorRuns(columnCells(a.bits)));
 for(const bits of [[],[[]],[[],[]],[[true],[true]],[[false,true,true],[true,false]],[[true,true,true],[],[true]],[[true],[false],[true]]])columns.add(`rows:${columns.cases.length}`,'column_separator_runs',{bits},a=>m.columns.columnSeparatorRuns(columnCells(a.bits)));
 for(const kind of ['sbcs','dbcs-lead','dbcs-tail','so','si','attr','unmappable'])columns.add(`kind:${kind}`,'column_separator_runs',{kind},a=>m.columns.columnSeparatorRuns([[cell(' ',{kind:a.kind,columnSeparator:true,nonDisplay:true}),cell(' ',{columnSeparator:true}),cell(' ',{columnSeparator:false}),cell(' ',{columnSeparator:true})]]));
 return {models,groups:Object.fromEntries(Object.entries(groups).map(([key,value])=>[key,{cases:value.cases,...(value.result_projection?{result_projection:value.result_projection}:{})}]))};
}

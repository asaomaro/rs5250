/** JSの値として読む境界を保存する。descriptor/prototype/配列holeのidentityは対象外。 */
/** Harness failures abort collection rather than impersonating an original exception. */
export class OracleFailure extends Error {}
export const units = value => Array.from({length:value.length}, (_,i)=>value.charCodeAt(i));
export const text = value => value.map(unit=>String.fromCharCode(unit)).join('');
export function bits(value) {
  const data = new DataView(new ArrayBuffer(8));
  data.setFloat64(0,value,false);
  return data.getBigUint64(0,false).toString(16).padStart(16,'0');
}
export function tagged(value) {
  if(value===undefined)return {kind:'undefined'};
  if(value===null)return {kind:'null'};
  if(typeof value==='string')return {kind:'string',units:units(value)};
  if(typeof value==='boolean')return {kind:'boolean',value};
  if(typeof value==='number')return {kind:'number',bits:bits(value),...(Number.isFinite(value)&&!Object.is(value,-0)?{value}:{special:Number.isNaN(value)?'nan':value===Infinity?'positive_infinity':value===-Infinity?'negative_infinity':'negative_zero'})};
  // Array.from reads holes as undefined; descriptor/identity is intentionally outside this contract.
  if(Array.isArray(value)){
    const items=Array.from(value,tagged);
    if(items.length>=64){
      const runs=[];let previous;
      for(const item of items){const encoded=JSON.stringify(item);if(encoded===previous)runs.at(-1).count++;else{runs.push({count:1,item});previous=encoded;}}
      if(runs.length*2<items.length)return {kind:'array',encoding:'rle',length:items.length,runs};
    }
    return {kind:'array',items};
  }
  if(typeof value==='object'&&Object.getPrototypeOf(value)===Object.prototype)return {kind:'object',entries:Object.keys(value).sort().map(key=>({key:units(key),value:tagged(value[key])}))};
  throw new Error('unsupported synthetic value');
}
export function restore(value) {
  switch(value.kind){
    case 'undefined':return undefined;
    case 'null':return null;
    case 'boolean':return value.value;
    case 'string':return text(value.units);
    case 'number': {const data=new DataView(new ArrayBuffer(8));data.setBigUint64(0,BigInt('0x'+value.bits),false);return data.getFloat64(0,false);}
    case 'array':return value.encoding==='rle'?value.runs.flatMap(run=>Array.from({length:run.count},()=>restore(run.item))):value.items.map(restore);
    case 'object':return Object.fromEntries(value.entries.map(e=>[text(e.key),restore(e.value)]));
    default:throw new Error('unknown tag');
  }
}
/** 原版の例外文言も値として保持し、engine文言を独立した仕様とは主張しない。 */
export function observe(call,projection=value=>value) {
  let value;
  try{value=call();}
  catch(error){if(error instanceof OracleFailure||!(error instanceof Error))throw error;return {error:{name:units(error.name),message:units(error.message),code:encodeObservation(error.code)}};}
  // A serializer failure is an oracle defect, not an exception from the original API.
  let projected;
  try{projected=projection(value);}
  catch(error){throw new OracleFailure('observation projection failed',{cause:error});}
  return {ok:encodeObservation(projected)};
}

/** Nested observers must propagate serializer defects instead of turning them into source errors. */
function encodeObservation(value){
  try{return tagged(value);}
  catch(error){throw new OracleFailure('observation serialization failed',{cause:error});}
}

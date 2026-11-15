/* Native測定専用。製品HTMLへ含めない。両OSの期待値/操作順はここだけで所有する（D25）。 */
(() => {
  'use strict';
  const fail = code => { throw new Error(code); };
  const check = (value, code) => { if (!value) fail(code); };
  // Snapshot the harness manifest so page globals cannot change coverage after injection.
  const sourceManifest=window.__scsProbeManifest;
  const plain=value=>value!==null&&typeof value==='object'&&!Array.isArray(value)&&Object.getPrototypeOf(value)===Object.prototype;
  check(plain(sourceManifest)&&sameKeys(sourceManifest,['version','cases'])&&sourceManifest.version===1,'manifest_shape');
  function sameKeys(value,keys){return Object.keys(value).sort().join(',')===keys.sort().join(',');}
  check(Array.isArray(sourceManifest.cases)&&sourceManifest.cases.length>0&&sourceManifest.cases.length<=32,'manifest_cases');
  const names=new Set();
  const manifest=Object.freeze(sourceManifest.cases.map(entry=>{
    check(plain(entry)&&sameKeys(entry,['name','expectedSteps']),'manifest_case');
    check(typeof entry.name==='string'&&/^[a-z][a-z0-9-]{0,31}$/.test(entry.name)&&!names.has(entry.name),'manifest_name');
    check(Number.isSafeInteger(entry.expectedSteps)&&entry.expectedSteps>0&&entry.expectedSteps<=512,'manifest_steps');
    names.add(entry.name);return Object.freeze({name:entry.name,expectedSteps:entry.expectedSteps});
  }));
  const points = text => Array.from(text,ch=>ch.codePointAt(0));
  const same = (a,b) => JSON.stringify(a)===JSON.stringify(b);
  const shown = element => {
    for(let node=element;node&&node.nodeType===1;node=node.parentElement) {
      const style=getComputedStyle(node);
      if(style.display==='none'||style.visibility==='hidden')return false;
    }
    return true;
  };
  const close=(a,b)=>Math.abs(a-b)<=1.6;
  const copyGuard=element=>{const style=getComputedStyle(element);return (style.userSelect||style.webkitUserSelect||style.getPropertyValue('-webkit-user-select'))==='none';};
  const fontHeads=['ui-monospace','BIZ UDGothic','MS Gothic','HackGen Console NF','UDEV Gothic NF','PlemolJP Console NF','Cica'];
  let kind,actions,state,doc,identity,keys,clicks,wheels,prepared,verified,checks,fontVisits,shiftColors;
  const root = () => {
    check(document===doc&&window.__scsProbeDocument===identity,'document_identity');
    check(document.hasFocus(),'document_focus');
    check(document.scripts.length===0,'product_script');
    check(!document.querySelector('script,link,img,iframe'),'external_asset');
  };
  const currentFigure = () => document.querySelector(`figure.pg[data-page="${state.page}"]`);
  const labelFor=id=>Array.from(document.querySelectorAll('label')).find(label=>label.htmlFor===id&&shown(label));
  const activeLabel=id=>id.startsWith('g')?`g${(Number(id.slice(1))+1)%7}`:id.startsWith('s')?`s${(Number(id.slice(1))+1)%3}`:id;
  const glyph=(row,text,x,columns,sx,sy,top=false)=>({row,text,x,columns,sx,sy,top});
  const glyphs = () => {
    const a=state.reading?0xff71:97,b=state.reading?0xff72:98;
    if(kind==='width-mismatch')return Array.from({length:200},(_,x)=>glyph(0,[167],x,1,1,1));
    if(kind==='reading-width')return [glyph(0,[state.reading?118:167],0,1,1,1),glyph(0,[a],1,1,1,1),glyph(0,[b],2,1,1,1)];
    if(kind==='raw-paint')return [glyph(0,[a],240,1,.5,2,true),glyph(0,[0x2000b],242,2,1,1)];
    if(state.page===3)return [];
    if(state.page===2)return [glyph(1,[0x6a5f],1,2,2,.5)];
    return [glyph(1,[65],0,1,2,2,true),glyph(1,[66],2,1,2,2,true),glyph(2,[a],0,1,.5,1),glyph(2,[b],.5,1,.5,1),glyph(3,[0x6a5f],1,2,1,1),glyph(3,[a],0,1,1,1)];
  };
  const focusOutline = id => {
    check(document.activeElement.id===id,'active_element');
    const label=labelFor(activeLabel(id));check(!!label,'focus_label');
    const style=getComputedStyle(label);
    check(style.outlineStyle!=='none'&&parseFloat(style.outlineWidth)>=2&&parseFloat(style.outlineOffset)>=2,'focus_outline');
  };
  /** Measure a complete Nch expression in the inherited font (20261114-native-tn5250-wire D32).
   * Multiplying a rounded 1ch SVG width accumulates error at distant positions.
   * Keep the independent ruler out of flow and remove it even when measurement fails. */
  const cssWidthInCh = (parent,columns) => {
    check(Number.isFinite(columns)&&columns>=0,'css_ch_input');
    const ruler=document.createElement('span');
    ruler.setAttribute('aria-hidden','true');
    ruler.style.cssText='position:fixed;visibility:hidden;pointer-events:none;display:block;left:0;top:0;height:0;padding:0;border:0;margin:0;min-width:0;max-width:none;font:inherit';
    ruler.style.width=`${columns}ch`;
    try {
      parent.appendChild(ruler);
      const width=ruler.getBoundingClientRect().width;
      check(Number.isFinite(width)&&width>=0,'css_ch_ruler');return width;
    } finally {ruler.remove();}
  };
  const geometry = () => {
    const figure=currentFigure(),paper=figure.querySelector('.paper'),sheet=figure.querySelector('.sheet');
    const rows=Array.from(figure.querySelectorAll('.ln'));
    const texts=Array.from(figure.querySelectorAll('svg text')).filter(shown),expected=glyphs();
    check(texts.length===expected.length,'paint_count');
    const paperRect=paper.getBoundingClientRect(),sheetRect=sheet.getBoundingClientRect();
    for(let i=0;i<expected.length;i++) {
      const spec=expected[i],text=texts[i],svg=text.closest('svg'),anchor=svg.closest('.paint-anchor');
      check(same(points(text.textContent),spec.text),'paint_text');
      check(anchor.getAttribute('aria-hidden')==='true'&&copyGuard(anchor),'paint_copy_guard');
      check(text.parentElement.getAttribute('transform')===`scale(${spec.sx},${spec.sy})`,'paint_scale');
      check(text.getAttribute('text-anchor')==='middle'&&text.getAttribute('x')==='50%','paint_anchor');
      check(text.getAttribute('dominant-baseline')===(spec.top?'text-before-edge':'alphabetic'),'paint_baseline');
      check(getComputedStyle(anchor).verticalAlign===(spec.top?'text-top':'baseline'),'paint_vertical_align');
      const rect=text.getBoundingClientRect(),viewport=svg.getBoundingClientRect(),box=text.getBBox(),rowRect=rows[spec.row].getBoundingClientRect();
      check(viewport.width>0&&viewport.height>0,'svg_viewport');
      check(close(anchor.getBoundingClientRect().x-rowRect.x,cssWidthInCh(rows[spec.row],spec.x)),'paint_position');
      check(close((rect.left+rect.right)/2,viewport.left+viewport.width*spec.sx/2),'paint_center');
      check(close(rect.top,viewport.top+box.y*spec.sy)&&close(rect.height,box.height*spec.sy),'paint_vertical_geometry');
      check(spec.top?box.y>=-1.6:box.y<0,'paint_vertical_origin');
      const left=paperRect.left+paper.clientLeft-paper.scrollLeft,top=paperRect.top+paper.clientTop-paper.scrollTop;
      check(rect.left>=left-1.6&&rect.right<=left+paper.scrollWidth+1.6&&rect.top>=top-1.6&&rect.bottom<=top+paper.scrollHeight+1.6,'paint_scroll_bounds');
      check(sheetRect.width>=cssWidthInCh(rows[spec.row],spec.x+spec.columns*spec.sx)-1.6,'paint_layout_extent');
      check(sheetRect.bottom>=rect.bottom-1.6,'paint_layout_height');
    }
    const lineHeight=parseFloat(getComputedStyle(sheet).lineHeight);
    for(let i=1;i<rows.length;i++)check(close(rows[i].getBoundingClientRect().top-rows[i-1].getBoundingClientRect().top,lineHeight),'line_grid_height');
    if(kind==='width-mismatch') {
      check(sheet.scrollWidth<=sheetRect.width+1.6,'semantic_sheet_overflow');
      const style=getComputedStyle(paper),padding=parseFloat(style.paddingLeft)+parseFloat(style.paddingRight);
      check(paper.scrollWidth<=sheetRect.width+padding+1.6,'semantic_paper_overflow');
      check(close(rows[0].getBoundingClientRect().height,lineHeight),'semantic_row_height');
      check(sheetRect.width>=cssWidthInCh(rows[0],200),'semantic_typed_width');
    }
    const horizontal=Array.from(figure.querySelectorAll('.hr')),vertical=Array.from(figure.querySelectorAll('.vr'));
    if(kind==='main'&&state.page===1) {
      check(horizontal.length===1&&vertical.length===1,'rule_count');
      const h=horizontal[0],v=vertical[0],hs=getComputedStyle(h),vs=getComputedStyle(v);
      check(shown(h)&&shown(v),'rule_visible');
      check(copyGuard(h),'horizontal_rule_copy_guard');
      check(copyGuard(v),'vertical_rule_copy_guard');
      // WebView2 at 150% reports 3px as 2.66667px: validate the authored width
      // exactly, then allow only one device pixel of rasterization rounding.
      const borderWidth=(authored,computed,expected)=>parseFloat(authored)===expected&&
        parseFloat(computed)>0&&Math.abs(parseFloat(computed)-expected)<1/devicePixelRatio+0.00001;
      check(hs.borderBottomStyle==='dotted'&&borderWidth(h.style.borderBottomWidth,hs.borderBottomWidth,2),'horizontal_rule_style');
      check(vs.borderLeftStyle==='double'&&borderWidth(v.style.borderLeftWidth,vs.borderLeftWidth,3),'vertical_rule_style');
      const row=rows[0],rr=row.getBoundingClientRect(),hr=h.getBoundingClientRect(),vr=v.getBoundingClientRect();
      check(close(hr.x-rr.x,cssWidthInCh(row,1.5))&&close(hr.width,cssWidthInCh(row,3)),'horizontal_rule_geometry');
      check(close(hr.bottom,rr.bottom),'horizontal_rule_baseline');
      check(close(vr.x-rr.x,cssWidthInCh(row,.5))&&close(vr.top,rr.top)&&close(vr.bottom,rr.bottom),'vertical_rule_geometry');
      checks.rules++;
    }else check(horizontal.length===0&&vertical.length===0,'rule_absence');
    if(kind==='main'&&state.page===3)check(rows.length===0&&texts.length===0,'blank_page');
    if((kind==='main'&&state.page===1)||kind==='raw-paint'||kind==='width-mismatch'||kind==='reading-width')check(paper.scrollWidth>paper.clientWidth,'horizontal_overflow');
    checks.geometry++;
  };
  const selection = () => {
    const figure=currentFigure();let element,expected;
    if(kind==='main'&&state.page===1){element=figure.querySelectorAll('.semantic')[2];expected=[state.reading?0xff71:97,0x6a5f];}
    else if(kind==='raw-paint'){element=figure.querySelector('.semantic');expected=[];}
    else if(kind==='width-mismatch'){element=figure.querySelector('.semantic');expected=Array(200).fill(167);}
    else if(kind==='reading-width'){element=figure.querySelector('.semantic');expected=state.reading?[118,0xff71,0xff72]:[167,97,98];}
    else return;
    check(!!element,'semantic_element');
    const range=document.createRange();range.selectNodeContents(element);const selection=window.getSelection();selection.removeAllRanges();selection.addRange(range);
    try{check(same(points(selection.toString()),expected),'semantic_selection');}finally{selection.removeAllRanges();}
    checks.selection++;
  };
  const print = () => {
    const rules=[];
    for(const sheet of document.styleSheets)for(const rule of sheet.cssRules)if(rule.type===CSSRule.MEDIA_RULE&&rule.media.mediaText==='print')rules.push(rule);
    check(rules.length===1,'print_rule');const old=rules.map(rule=>rule.media.mediaText);
    try {
      for(const rule of rules)rule.media.mediaText='all';
      const pages=Array.from(document.querySelectorAll('figure.pg'));
      check(pages.every(shown),'print_pages');
      check(['header','.nav','.meta'].every(selector=>getComputedStyle(document.querySelector(selector)).display==='none'),'print_header');
      pages.forEach((page,index)=>{const style=getComputedStyle(page);check(index===pages.length-1?style.breakAfter==='auto'||style.pageBreakAfter==='auto':style.breakAfter==='page'||style.pageBreakAfter==='always','print_break');});
      checks.print++;
    } finally {rules.forEach((rule,i)=>{rule.media.mediaText=old[i];});}
    check(Array.from(document.querySelectorAll('figure.pg')).filter(shown).length===1,'print_restore');
  };
  const snapshot = () => {
    root();
    check(document.getElementById('t').checked===state.theme,'theme_state');
    check(document.getElementById(`g${state.font}`).checked,'font_state');
    check(document.querySelectorAll('input[name="g"]').length===7,'font_candidates');
    check(document.getElementById(`pg${state.page-1}`).checked,'page_state');
    const visible=Array.from(document.querySelectorAll('figure.pg')).filter(shown);
    check(visible.length===1&&Number(visible[0].dataset.page)===state.page,'visible_page');
    const reading=document.getElementById('k');
    if(kind==='width-mismatch')check(!reading,'reading_absence');else check(!!reading&&reading.checked===state.reading,'reading_state');
    if(kind==='main')check(document.getElementById(`s${state.sosi}`).checked,'shift_state');
    else check(document.querySelectorAll('input[name="s"]').length===0,'shift_absence');
    const colors=getComputedStyle(document.querySelector('.page')).backgroundColor.match(/[0-9.]+/g).slice(0,3).map(Number);
    check(same(colors,state.theme?[11,15,13]:[244,246,242]),'theme_render');
    const head=getComputedStyle(currentFigure().querySelector('.sheet')).fontFamily.split(',')[0].trim().replace(/^['"]|['"]$/g,'');
    check(head===fontHeads[state.font],'font_render');fontVisits[state.reading?1:0].add(state.font);
    if(kind==='main'){
      const marks=Array.from(currentFigure().querySelectorAll('.so'));
      check(marks.every(mark=>shown(mark)===(state.sosi!==0)),'shift_render');
      if(marks.length&&state.sosi!==0&&!state.theme){
        const color=getComputedStyle(marks[0]).color;
        if(shiftColors[state.sosi])check(shiftColors[state.sosi]===color,'shift_color_stable');else shiftColors[state.sosi]=color;
        if(shiftColors[1]&&shiftColors[2])check(shiftColors[1]!==shiftColors[2],'shift_color_difference');
      }
    }
    geometry();selection();
  };
  const plan = () => {
    const result=[];
    const add=(focus,kind,key,change,expectedFocus,extra={})=>result.push({focus,kind,key,change,expectedFocus,...extra});
    add(null,'none',null,{});
    add('t','key','Space',{theme:true},'t');add('t','key','Space',{theme:false},'t');
    add('t','key','Tab',{},'g0');
    if(kind==='main'){add('s1','key','ArrowRight',{sosi:2},'s2');add(null,'click',null,{sosi:0},'s0',{label:'s0'});add('s0','key','ArrowRight',{sosi:1},'s1');}
    const fonts=()=>{for(let i=0;i<6;i++)add(`g${i}`,'key','ArrowRight',{font:i+1},`g${i+1}`);add(null,'click',null,{font:0},'g0',{label:'g0'});};
    fonts();
    if(kind!=='width-mismatch'){add('k','key','Space',{reading:!state.reading},'k');fonts();add('k','key','Space',{reading:state.reading},'k');}
    add(null,'wheel',null,{},null);
    if(kind==='main') {
      add('pg0','key','ArrowRight',{page:2},'pg1');add('pg1','key','ArrowRight',{page:3},'pg2');
      add(null,'click',null,{page:1},'pg0',{label:'pg0'});
    }
    add(null,'none',null,{},null,{print:true});return result;
  };
  window.__scsProbe={
    initialize(value) {
      check(manifest.some(entry=>entry.name===value),'fixture_kind');kind=value;doc=document;identity={};window.__scsProbeDocument=identity;
      keys=[];clicks=[];wheels=[];prepared=null;verified=0;checks={geometry:0,selection:0,print:0,rules:0};fontVisits=[new Set(),new Set()];shiftColors={};
      state={theme:false,font:0,page:1,sosi:kind==='main'?1:null,reading:false};
      document.addEventListener('keydown',event=>keys.push({key:event.key,trusted:event.isTrusted}),true);
      document.addEventListener('click',event=>clicks.push({label:event.target.closest('label')?.htmlFor||'',trusted:event.isTrusted}),true);
      document.addEventListener('wheel',event=>wheels.push({x:event.deltaX,trusted:event.isTrusted}),true);
      actions=plan();check(actions.length===manifest.find(entry=>entry.name===kind).expectedSteps,'manifest_step_mismatch');root();check(document.querySelectorAll('figure.pg').length===(kind==='main'?3:1),'page_count');
      return {actionCount:actions.length};
    },
    prepare(index) {
      root();check(Number.isInteger(index)&&index===verified&&index<actions.length,'step_order');
      const action=actions[index];if(action.focus)document.getElementById(action.focus).focus();
      root();prepared={index,keyCount:keys.length,clickCount:clicks.length,wheelCount:wheels.length,scroll:currentFigure().querySelector('.paper').scrollLeft};
      if(action.kind==='key')return {kind:'key',key:action.key,code:action.key,vk:({Space:32,Tab:9,ArrowRight:39})[action.key]};
      if(action.kind==='click'){const label=labelFor(action.label);check(!!label,'click_label');const box=label.getBoundingClientRect();return {kind:'click',x:box.x+box.width/2,y:box.y+box.height/2};}
      if(action.kind==='wheel'){const paper=currentFigure().querySelector('.paper');paper.scrollLeft=0;prepared.scroll=0;const box=paper.getBoundingClientRect();return {kind:'wheel',x:box.x+Math.min(box.width,innerWidth-box.x)/2,y:box.y+Math.min(box.height,innerHeight-box.y)/2,deltaX:4096,deltaY:0,ticks:128};}
      return {kind:'none'};
    },
    verify(index) {
      root();check(prepared&&prepared.index===index&&index===verified,'step_order');const action=actions[index];
      if(action.kind==='key'){const events=keys.slice(prepared.keyCount);check(events.length===1&&events[0].trusted&&events[0].key===(action.key==='Space'?' ':action.key),'trusted_key');}
      if(action.kind==='click'){const events=clicks.slice(prepared.clickCount);check(events.some(e=>e.trusted&&e.label===action.label),'trusted_click');}
      if(action.kind==='wheel'){
        const paper=currentFigure().querySelector('.paper');check(wheels.slice(prepared.wheelCount).some(e=>e.trusted&&e.x>0)&&paper.scrollLeft>prepared.scroll,'trusted_wheel');
        if(kind==='raw-paint'){const glyph=currentFigure().querySelector('svg text').getBoundingClientRect(),box=paper.getBoundingClientRect();check(glyph.left>=box.left-1.6&&glyph.right<=box.right+1.6,'wheel_reveals_paint');}
      }
      Object.assign(state,action.change);if(action.expectedFocus)focusOutline(action.expectedFocus);
      snapshot();if(action.print)print();verified++;prepared=null;return {ok:true,index};
    },
    summary() {root();check(verified===actions.length&&checks.geometry===actions.length&&checks.print===1,'incomplete_steps');check(kind!=='main'||checks.rules>0,'rule_coverage');check(kind==='width-mismatch'?fontVisits[0].size===7&&fontVisits[1].size===0:fontVisits.every(set=>set.size===7),'font_reading_coverage');return {ok:true,kind,steps:verified,fontCandidates:7};}
  };
})();

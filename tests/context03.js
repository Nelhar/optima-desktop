;(async()=>{
 const pass=[],fail=[];
 const ok=(value,id)=>(value?pass:fail).push(id);
 const need=(value,what)=>{if(!value)throw Error(what);return value};
 const err=(id,error)=>{fail.push(id+'.err');console.error('context03 '+id,error)};
 const paint=()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
 const settled=()=>new Promise(r=>setTimeout(r,1500)); // Concept 02 completes after 1100 ms.
 const buttonAt=(root,a)=>{const box=$(root);return box&&findA(a,box)};
 const click=(el,what)=>need(el&&!el.disabled&&el,what).click();
 const tap=(root,a)=>click(buttonAt(root,a),root+' '+a);
 const bar=a=>tap('.sys',a),dlg=a=>tap('.pop',a),doc=a=>tap('.front',a);
 const edit=(el,value)=>{
   need(el,'input');el.focus();el.value=value;
   el.dispatchEvent(new Event('input',{bubbles:true}));return el;
 };
 const search=value=>{bar('search');return edit($('#search'),value)};
 const field=()=>$('.front input[data-criterion="1"]');
 const helperBody=()=>$('.front .helper .inside');
 const photo='Вечер на озере.jpg';
 const ids=['downloads|'+photo,'pictures|'+photo];
 const hits=()=>$$('#results button').filter(el=>el.dataset.name61===photo);
 const shownPhoto=(id,dir)=>front()?.fileId===id&&$('.front h2')?.textContent===photo&&
   !!$('.front .inside small')?.textContent.includes(dir);
 const atSize=(frame,w)=>{frame.style.cssText=`width:${w}px;height:738px;right:auto;bottom:auto`};
 let frame,style;
 function fresh(){
   pop='';model=base();group=pos=0;spaces=[space()];s=spaces[0];query='';night=false;history5=[];
   allApps=false;remove=-1;focusBack=focusArea='';exOnline.sd=true;
   clearTimeout(flashTimer);$('#status').textContent='';
   atSize(frame,1280);render();
 }
 const test=async(id,fn)=>{try{fresh();await fn()}catch(error){err(id,error)}};
 const stale=()=>/устар|(?:данные|книга|требования) изменил/iu.test(
   [helperBody()?.textContent,$('#status')?.textContent].join(' '));
 const book=()=>{bar('start');dlg('app:chart');return front()};
 const permit=()=>{doc('tool');tap('.front .helper','consent');tap('.front .helper .inside','allow')};
 const busy=w=>w?.k==='chart'&&w.tool==='running'&&!!buttonAt('.front .helper .inside','dismiss');
 const lab=mode=>{dlg('lab');dlg('look:'+mode);dlg('applyLook')};
 const svg=()=>need($('.dock [data-symbol="folder"] svg'),'folder SVG').outerHTML;
 const undoOff=()=>!!buttonAt('.pop','undo')?.disabled;

 try{
   const directives=($('meta[http-equiv="Content-Security-Policy"]')?.content||'').split(';').map(x=>x.trim());
   const script=document.currentScript;
   need(script&&document.scripts.length===1&&!script.hasAttribute('src')&&
     directives.includes("default-src 'none'")&&directives.includes("connect-src 'none'"),'offline inline page');
   frame=need($('#studio'),'studio');style=frame.style.cssText;
   await paint();

   await test('start',()=>{
     search('Вечер');const found=hits();
     ok(found.length===2&&found.every((b,i)=>b.dataset.key61===ids[i]),'start.hits');
     click(found[1],'second photo result');
     ok(!$('.pop')&&shownPhoto(ids[1],'Фотографии'),'start.second');
     bar('start');
     ok($('#search')?.value===''&&!!$('#results .tiles')&&!hits().length,'start.clean');
   });

   await test('twins',()=>{
     search('Вечер');click(hits().find(el=>el.dataset.key61===ids[0]),'Downloads photo result');
     ok(shownPhoto(ids[0],'Загрузки'),'twins.first');
     search('Вечер');click(hits().find(el=>el.dataset.key61===ids[1]),'Pictures photo result');
     ok(shownPhoto(ids[1],'Фотографии'),'twins.second');
     const live=s.wins.map(w=>w.fileId).filter(id=>ids.includes(id));
     ok(live.length===2&&new Set(live).size===2,'twins.ids');
     const entries=()=>$$('.pop button.item').filter(el=>el.textContent.includes(photo)&&!el.disabled);
     const inactive=()=>entries().find(el=>el.matches('.background,.rest'));
     bar('windows');const listed=entries();
     ok(listed.length===2,'twins.list');
     click(inactive()||listed[0],'first window entry');
     ok(shownPhoto(ids[0],'Загрузки'),'twins.raise-first');
     bar('windows');const other=inactive();
     if(other)click(other,'other window entry');
     ok(!!other&&shownPhoto(ids[1],'Фотографии'),'twins.raise-second');
   });

   await test('bookbase',async()=>{
     const w=book(),input=field();
     ok(input?.value===''&&!input.readOnly&&!input.disabled,'book.blank');
     permit();ok(busy(w),'book.runs');
     await settled();
     ok(w.tool==='done'&&!!buttonAt('.front .helper .inside','cite:1')&&
       !!buttonAt('.front .helper .inside','cite:2')&&!stale(),'book.current');
   });

   await test('bookrace',async()=>{
     const w=book(),value='Код подтверждён';permit();
     const input=need(field(),'criterion while checking');input.focus();
     ok(busy(w),'race.runs');
     ok(!input.readOnly&&!input.disabled&&document.activeElement===input,'race.editable');
     // A synthetic input event also probes the in-flight handler if the field is locked.
     edit(input,value);
     await settled();
     ok(stale(),'race.stale');
     ok(field()?.value===value,'race.value');
     doc('max'); // Rebuild through a real command; a DOM-only value must not pass.
     ok(field()?.value===value,'race.saved');
   });

   await test('sd',()=>{
     tap('.shortcuts','ex:pc');
     const q=()=>$('.front .exQuery'),rows=()=>$$('.front .exList .exRow');
     const card=()=>rows().find(el=>el.dataset.a==='ex:sd');
     const selected=()=>rows().filter(el=>el.matches('.picked61[aria-pressed="true"]'));
     const sameScope=()=>front()?.k==='folder'&&exTab(front()).path==='pc'&&q()?.value==='SD';
     const toggle=()=>{
       tap('.front .explorer','ex:devices');tap('.front .exDevices','ex:toggle:sd');
       tap('.front .exDevices','ex:devices');
     };
     edit(q(),'SD');const row=need(card(),'SD row in This PC results'),id=row.dataset.key61;
     click(row,'select SD row');
     ok(sameScope()&&!!id&&selected().length===1&&selected()[0]===row,'sd.picked');
     toggle();ok(sameScope()&&!card()&&!selected().length,'sd.gone');
     toggle();const restored=card();
     ok(sameScope()&&!!id&&restored?.dataset.key61===id,'sd.back');
     ok(!!restored&&selected().length===1&&selected()[0]===restored,'sd.selected');
   });

   await test('mono',()=>{
     const before=svg();bar('settings');ok(undoOff(),'mono.empty');
     lab('mono');
     ok(svg()===before,'mono.same');ok(undoOff(),'mono.no-step');
   });

   await test('undo',()=>{
     const before=svg();bar('settings');lab('accent');
     ok(svg()!==before&&buttonAt('.pop','undo')?.disabled===false,'undo.changed');
     dlg('undo');ok(svg()===before&&undoOff(),'undo.restored');
   });

   await test('reset',()=>{
     const dockEdge=()=>$('.dock')?.dataset.edge;
     const startEdge=dockEdge(),mono=svg();bar('settings');lab('original');
     const color=svg();ok(color!==mono,'reset.color');dlg('hide');
     tap('.dock','edge:dock');dlg('place:dock:top');
     ok(dockEdge()==='top'&&dockEdge()!==startEdge,'reset.moved');
     bar('settings');dlg('reset');
     ok(dockEdge()===startEdge,'reset.panel');ok(svg()===color,'reset.ink');
   });

   await test('size',async()=>{
     const work=()=>need($('.work'),'work area');
     const wide=()=>work().clientWidth>=820&&work().clientHeight>=440;
     const joined=()=>{
       const left=$('[data-win="pdf"].joined'),right=$('[data-win="pdf1"].joined');
       if(!left||!right||!s.pair)return false;
       const a=left.getBoundingClientRect(),b=right.getBoundingClientRect();
       return a.width>0&&b.width>0&&a.right<=b.left+1;
     };
     const value='Вечер';
     const caret=()=>{
       const el=$('#search');return !!el&&document.activeElement===el&&el.value===value&&
         el.selectionStart===1&&el.selectionEnd===3&&!!el.closest('.pop[aria-modal="true"]');
     };
     bar('windows');dlg('receipt:0');bar('windows');dlg('receipt:1');
     bar('windows');dlg('pair');dlg('join');
     ok(wide()&&joined(),'size.wide');
     search(value).setSelectionRange(1,3);ok(caret()&&hits().length===2,'size.search');
     atSize(frame,700);await paint();
     ok(!wide()&&Math.abs($('.desk').getBoundingClientRect().width-700)<1,'size.narrow');
     ok(caret(),'size.caret-narrow');
     ok(s.wins.some(w=>w.k==='pdf'&&w.doc===0)&&s.wins.some(w=>w.k==='pdf1'&&w.doc===1),'size.docs');
     atSize(frame,1280);await paint();
     ok(wide()&&joined(),'size.pair-back');ok(caret()&&hits().length===2,'size.caret-back');
   });
 }catch(error){err('harness',error)}
 finally{
   clearTimeout(flashTimer);
   if(frame){s=space();frame.style.cssText=style}
   const pre=document.createElement('pre');pre.style.whiteSpace='pre-wrap';
   pre.textContent=JSON.stringify({pass,fail});document.body.replaceChildren(pre);
 }
})();

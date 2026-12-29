;(async()=>{
 const pass=[],fail=[];
 const ok=(value,id)=>(value?pass:fail).push(id);
 const need=(value,what)=>{if(!value)throw Error(what);return value};
 const paint=()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
 const idle=()=>new Promise(resolve=>setTimeout(resolve,1500)); // Concept 03 replies after 1100 ms.
 const frame=$('#studio');
 const at=(root,a)=>{const box=$(root);return box&&findA(a,box)};
 const visible=el=>!!(el?.getClientRects().length&&!el.closest('[inert]'));
 const click=(el,what)=>need(el&&!el.disabled&&visible(el)&&el,what).click();
 const tap=(root,a)=>click(at(root,a),root+' '+a);
 const bar=a=>tap('.sys',a),dlg=a=>tap('.pop',a),doc=a=>tap('.front',a),dock=a=>tap('.dock',a);
 const input=(el,value)=>{
   need(el&&!el.disabled&&!el.readOnly,'редактируемое поле');
   el.focus();el.value=value;el.dispatchEvent(new Event('input',{bubbles:true}));
   return el;
 };
 const criterion=i=>$(`.front input[data-criterion="${i}"]`);
 const focus=(el,what)=>{
   need(visible(el),what);el.focus();need(document.activeElement===el,what+' (фокус)');return el;
 };
 const key=(value,options={})=>document.activeElement.dispatchEvent(
   new KeyboardEvent('keydown',{key:value,bubbles:true,cancelable:true,...options}));
 const ctrlZ=()=>key('z',{ctrlKey:true,code:'KeyZ'});
 const size=w=>{frame.style.cssText=`width:${w}px;height:738px;right:auto;bottom:auto`};
 const clearTimers=()=>{for(const w of s.wins)clearTimeout(w.checkTimer);clearTimeout(flashTimer)};
 function fresh(){
   clearTimers();$('#status').textContent='';
   pop='';model=base();group=pos=0;spaces=[space()];s=spaces[0];query='';night=false;
   history5=[];allApps=false;remove=-1;focusBack=focusArea='';
   size(1280);render();
 }
 const test=async(id,fn)=>{
   try{fresh();await paint();await fn()}
   catch(error){fail.push(id+'.setup: '+error.message)}
 };
 const book=()=>{bar('start');dlg('app:chart')};
 const receipt=i=>{bar('windows');dlg('receipt:'+i)};
 const pane=()=>$('.front .helper .inside');
 const permit=()=>{doc('tool');tap('.front .helper .inside','consent');tap('.front .helper .inside','allow')};
 const running=()=>!!at('.front .helper .inside','dismiss')&&/проверяем/iu.test(pane()?.textContent||'');
 const cites=()=>$$('.front .helper .inside button[data-a^="cite:"]');
 const status=()=>$('#status')?.innerText||'';
 const edited='Письмо отправлено';
 const photo='Вечер на озере.jpg';
 const photoInPictures=()=>$('.front h2')?.textContent===photo&&
   !!$('.front .inside small')?.textContent.includes('Фотографии');
 const photoEntries=()=>$$('.sys .running button').filter(el=>el.textContent.includes(photo));
 const onlyPictures=()=>{
   const entries=photoEntries(),label=entries[0]?.getAttribute('aria-label')||'';
   return entries.length===1&&label.includes('Фотографии')&&!label.includes('Загрузки');
 };
 const openPicturesPhoto=()=>{
   bar('search');input($('#search'),'Вечер');
   const hits=$$('#results button').filter(b=>b.dataset.name61===photo);
   need(hits.some(b=>b.dataset.key61==='downloads|'+photo),'одноимённый снимок из Загрузок в выдаче');
   click(hits.find(b=>b.dataset.key61==='pictures|'+photo),'точный снимок из Фотографий в выдаче');
   need(photoInPictures()&&onlyPictures(),'исходно открыт только снимок из Фотографий');
 };
 const pinnedPhoto=()=>tap('.dock [data-group]','app:photo');

 try{
   need(frame,'студия');
   // As in concept03: if the preview does not own focus, wait for a real activation.
   if(!document.hasFocus())await new Promise(resolve=>{
     const start=document.createElement('button');start.type='button';start.textContent='Начать проверку фокуса';
     start.style.cssText='position:fixed;inset:30% auto auto 15%;z-index:10000;background:white;color:black;padding:20px';
     start.onclick=()=>{start.remove();resolve()};document.body.append(start);
   });
   need(document.hasFocus(),'предпросмотр должен получить клавиатурный фокус');

   await test('photo.front',()=>{
     openPicturesPhoto();pinnedPhoto();
     ok(onlyPictures(),'photo.front.no-downloads-twin');
   });
   await test('photo.background',()=>{
     openPicturesPhoto();doc('locate');
     const selected=$('.front .exList .picked61[aria-pressed="true"]');
     need(selected?.dataset.key61==='pictures|'+photo&&
       $('.front .exTab.current button')?.getAttribute('aria-label')==='Фотографии'&&onlyPictures(),
       'Проводник поднят над снимком, выделен файл из Фотографий');
     pinnedPhoto();
     ok(photoInPictures(),'photo.background.raises-pictures');
     ok(onlyPictures(),'photo.background.no-downloads-twin');
   });

   await test('undo.cell',()=>{
     book();need(criterion(1)?.value==='','пустой исходный критерий');
     input(criterion(1),edited);
     const other=focus(criterion(2),'другая ячейка'),before=other.value;
     ok(ctrlZ(),'undo.cell.not-canceled');
     const stayed=document.activeElement===other;
     doc('max'); // Read the book again, not just the pre-render input value.
     ok(stayed&&criterion(1)?.value===edited&&criterion(2)?.value===before,'undo.cell.no-book-undo');
   });
   await test('undo.outside',()=>{
     book();need(criterion(1)?.value==='','пустой исходный критерий');
     input(criterion(1),edited);doc('max');
     need(criterion(1)?.value===edited,'правка сохранилась после перестройки окна');
     const other=criterion(2).value;
     focus($('.front .page'),'фокус вне редактора, в книге');
     const canceled=!ctrlZ();
     ok(canceled&&criterion(1)?.value===''&&criterion(2)?.value===other,'undo.outside.reverts-book');
   });

   await test('resize.tool',async()=>{
     book();doc('tool');input(criterion(1),edited);
     need(document.activeElement===criterion(1),'фокус сначала в ячейке');
     const tool=()=>at('.front .helper .inside','consent');
     need(visible(criterion(1))&&visible(tool()),'широкое окно: видны книга и инструмент');
     focus(tool(),'фокус перенесён с ячейки в инструмент');
     size(510);await paint();
     const tab=at('.front .paneTabs','review');
     ok(visible(tab)&&tab.getAttribute('aria-pressed')==='true'&&!visible(criterion(1)),
       'resize.tool.narrow-selects-review');
     ok(visible(tool())&&document.activeElement===tool(),'resize.tool.narrow-keeps-focus');
     size(1280);await paint();
     ok(visible(criterion(1))&&criterion(1).value===edited&&visible(tool())&&document.activeElement===tool(),
       'resize.tool.wide-keeps-focus-and-edit');
   });

   for(const skin of ['A','B'])await test('draft.skin-'+skin,()=>{
     const groupTitle=()=>$('.dock [data-group="0"]')?.getAttribute('aria-label');
     bar('settings');
     const name=need($('#groupName'),'имя острова'),saved=name.value,draft='  Черновик острова  ';
     need(saved&&groupTitle()===saved&&$('.desk')?.dataset.skin==='A','исходное имя и облик A');
     input(name,draft);
     click(focus(at('.pop','skin:'+skin),'кнопка облика '+skin),'выбор облика '+skin);
     ok($('.desk')?.dataset.skin===skin&&at('.pop','skin:'+skin)?.getAttribute('aria-pressed')==='true',
       'draft.skin-'+skin+'.appearance');
     ok(visible($('#groupName'))&&$('#groupName').value===draft,'draft.skin-'+skin+'.retains-draft');
     ok(groupTitle()===saved,'draft.skin-'+skin+'.not-committed');
   });

   await test('case.conflict',async()=>{
     const caseButtons=()=>$$('.dock button[data-a^="caseOpen:"]');
     const compose=label=>{
       dock('bundle');
       const refs=$$('.pop .caseList li b');
       need(refs.length===1&&refs[0].textContent===label,'состав дела: только '+label);
       input($('#caseName'),'Аудит');
     };
     receipt(0);compose('Квитанция.pdf');dlg('caseSave');
     const first=need(caseButtons().length===1&&caseButtons()[0].textContent.includes('Аудит')&&caseButtons()[0],
       'первое дело «Аудит» сохранено');
     const id=first.dataset.a;
     doc('close');book();compose('Требования.xlsx');
     const before=status();dlg('caseSave');await paint();
     const feedback=[$('.pop')?.innerText,$('#caseName')?.validationMessage,status()!==before?status():''].join(' ');
     ok(/уже\s+(?:есть|существ|сохран|использ|занят)|существующ|дубликат|одноим[её]н|совпад|конфликт|замен|перезапис|друг(?:ое|им)\s+(?:имя|название)|(?:назван|имя)[^.!?]{0,55}занят/iu.test(feedback),
       'case.conflict.explained');
     ok(caseButtons().length===1&&caseButtons()[0].dataset.a===id&&caseButtons()[0].textContent.includes('Аудит'),
       'case.conflict.no-second-shortcut');
     // A confirmation may return to the original bundle dialog on Escape.
     for(let i=0;i<2&&$('.pop');i++)key('Escape');
     doc('close');dock(id);
     ok($('.front')?.dataset.win==='pdf'&&$$('.sys .running button').length===1,
       'case.conflict.first-composition-unchanged');
   });

   await test('pair.split',()=>{
     const entry=k=>$(`.sys .running button[data-a="app:${k}"]`);
     const restoredMin=k=>entry(k)?.classList.contains('rest')&&!$(`.window[data-win="${k}"]`);
     receipt(0);doc('min');receipt(1);doc('min');book();input(criterion(1),edited);
     need(restoredMin('pdf')&&restoredMin('pdf1')&&$('.front')?.dataset.win==='chart'&&
       entry('chart')?.classList.contains('active'),'до сцепления свёрнуты обе квитанции, активна книга');
     bar('windows');dlg('pair');dlg('join');
     need(['pdf','pdf1'].every(k=>visible($(`.window.joined[data-win="${k}"]`))),
       'ручная пара показала обе квитанции');
     doc('split');
     ok(!$('.window.joined'),'pair.split.unjoined');
     ok(restoredMin('pdf')&&restoredMin('pdf1'),'pair.split.restores-minimized');
     ok($('.front')?.dataset.win==='chart'&&entry('chart')?.classList.contains('active')&&criterion(1)?.value===edited,
       'pair.split.restores-active-book');
   });

   await test('check.current',async()=>{
     book();permit();need(running(),'проверка книги стартовала');await idle();
     ok([1,2].every(i=>!!at('.front .helper .inside','cite:'+i))&&
       /Предложения по книге/u.test(pane()?.textContent||''),'check.current.unchanged-book-has-result');
   });
   await test('check.race',async()=>{
     book();permit();need(running(),'проверка книги стартовала до правки');
     const version=()=>$('.front [data-book-version]')?.textContent;
     const before=need(version(),'номер версии до правки');
     input(criterion(1),edited);need(version()!==before,'правка попала в книгу во время проверки');
     await idle();
     const stale=()=>/устарел|неактуал/iu.test(pane()?.querySelector('h3')?.textContent||'')&&
       !!at('.front .helper .inside','consent')&&!running();
     const noResult=()=>!!pane()&&!cites().length&&!pane().querySelector('details')&&
       !/Предложения по книге|Проверка пройдена|Замечаний:/u.test(pane().textContent);
     ok(stale(),'check.race.final-stale');
     ok(noResult(),'check.race.no-result');
     doc('max');
     ok(criterion(1)?.value===edited&&stale()&&noResult(),'check.race.rebuild-preserves-edit-and-stale');
   });
 }catch(error){fail.push('harness: '+error.message)}
 finally{
   clearTimers();
   const json=JSON.stringify({pass,fail});
   const pre=document.createElement('pre'),result=document.createElement('button');
   pre.style.cssText='margin:16px;max-height:calc(100vh - 32px);overflow:auto';
   result.type='button';result.setAttribute('aria-label',json);result.textContent=json;
   result.style.cssText='display:block;width:100%;text-align:left;font:inherit;white-space:pre-wrap;overflow-wrap:anywhere;user-select:text';
   pre.append(result);document.body.replaceChildren(pre);
 }
})();

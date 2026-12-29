(async()=>{
 const pass=[],fail=[],ok=(v,k)=>(v?pass:fail).push(k),pause=ms=>new Promise(r=>setTimeout(r,ms));
 const hit=(root,a)=>{const zone=$(root),el=zone&&findA(a,zone);if(!el||el.disabled)throw Error('missing '+root+' '+a);el.click()};
 const bar=a=>hit('.sys',a),dlg=a=>hit('.pop',a),doc=a=>hit('.front',a),dock=a=>hit('.dock',a);
 const type=(el,text)=>{el.focus();el.value=text;el.dispatchEvent(new Event('input',{bubbles:true}))};
 const runTest=async(label,fn)=>{try{
  $('#studio').style.cssText='width:1280px;height:738px;right:auto;bottom:auto';
  pop='';model=base();group=pos=0;spaces=[space()];s=spaces[0];query='';night=false;history5=[];allApps=false;exOnline.sd=true;render();await fn();
 }catch(e){fail.push(label+': '+e.message)}};
 const search=id=>{bar('search');type($('#search'),id.split('|')[1]);const row=$$('#results button').find(b=>b.dataset.key61===id);if(!row)throw Error('no result '+id);row.click()};
 const save=name=>{dock('bundle');type($('#caseName'),name);dlg('caseSave')};
 const card='dcim|IMG_1216.jpg',book='docs|Требования.xlsx';
 const switchTo=n=>{bar('spaces');dlg(n===null?'newSpace':'space:'+n)};
 const toggle=()=>{doc('ex:devices');doc('ex:toggle:sd');doc('ex:devices')};
 await runTest('card',async()=>{
  search(book);search(card);save('Камера');const action=$('.dock [data-a^="caseOpen:"]').dataset.a;
  ok(s.cases[0].ids.includes(card)&&s.cases[0].ids.includes(book),'saved SD + book');doc('close');doc('close');
  switchTo(null);hit('.shortcuts','ex:pc');toggle();switchTo(0);dock(action);
  const sheet=front();ok(sheet?.k==='chart'&&s.wins.length===1&&s.cases[0].ids.includes(card),'only available, kept SD link');
  const cell=$('.front [data-criterion="1"]');type(cell,'Не потерять');await pause(2700);
  const status=()=>{const el=findA(action,$('.dock'));return el.textContent+' '+el.getAttribute('aria-label')};
  const partial=/1\s*(?:из|\/)\s*2/.test(status());
  ok(!$('#status').textContent&&partial,'persistent partial count');
  bar('windows');ok(/IMG_1216\.jpg/.test($('.pop').textContent)&&/SD-карта/.test($('.pop').textContent),'exact missing file and source');dlg('hide');
  switchTo(1);toggle();switchTo(0);doc('min');dock(action);
  ok(front()?.fileId===card&&win('chart')===sheet&&sheet.min&&s.wins.length===2,'retry missing only');
  ok(partial&&!/1\s*(?:из|\/)\s*2/.test(status()),'partial cleared');bar('windows');dlg('app:chart');
  ok($('.front [data-criterion="1"]')?.value==='Не потерять','draft survived recovery');
 });
 await runTest('mail',async()=>{
  const ids=['downloads|Приглашение.eml','docs|Планы.ics'];
  for(const id of ids){search(id);ok(fileIdentity(front())===id&&$('.front').textContent.includes(id.split('|')[1]),'exact '+id)}
  ok(ids.every(id=>documentRefs().includes(id)),'mail and calendar references');
  if(!ids.every(id=>documentRefs().includes(id))){fail.push('restore mail and calendar: missing references');return}
  save('Поездка');const action=$('.dock [data-a^="caseOpen:"]').dataset.a;doc('close');doc('close');dock(action);
  ok(ids.every(id=>s.wins.some(w=>fileIdentity(w)===id)),'restore mail and calendar');
 });
 const tool=a=>hit('.front .helper .inside',a);
 const permit=()=>{doc('tool');tool('consent');tool('allow')};
 await runTest('second consent',async()=>{
  search(book);const w=front();permit();type($('.front [data-book-code="3"]'),'');await pause(1350);
  ok(w.tool==='stale'&&w.checkRevision===1&&w.revision===2&&!w.result&&!$('.front .helper [data-a^="cite:"]'),'stale without links');
  tool('consent');ok(w.tool==='consent'&&!w.result,'requires fresh consent');tool('allow');await pause(1350);
  const issues=w.result?.links;
  ok(w.tool==='done'&&w.checkRevision===2&&issues?.length===3&&issues[0][0]===1&&issues[1][0]===2&&issues[1][2]===1&&issues[2][0]===3,'new revision and exact rows');
  const targets=$$('.front .helper [data-a^="cite:"]').map(el=>el.dataset.a+':'+el.dataset.cell);
  ok(targets.join(',')==='cite:1:criterion,cite:2:code,cite:1:code,cite:3:code','criterion, duplicate, original, empty code');
 });
 await runTest('book revoke',async()=>{
  search(book);const w=front();permit();tool('dismiss');await pause(1350);
  ok(!w.tool&&!w.result&&!$('.front .helper'),'book revoked');permit();doc('close');search(book);await pause(1350);
  ok(front()!==w&&!w.result&&!w.tool&&!front().tool&&!front().result,'book close isolates late result');
 });
 await runTest('conflict',async()=>{
  const name='Бюджет <А> "Я"',draft='  бюджет   <а> "я"  ';
  search(book);save(name);const first=s.cases[0];doc('close');search(card);save(draft);
  const escKey=()=>document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));
  ok(s.cases.length===1&&first.ids[0]===book&&$('.pop').textContent.includes(name)&&$('.pop').textContent.includes('IMG_1216.jpg'),'normalized conflict, literal names');
  dlg('caseUpdate');escKey();ok($('#caseName')?.value===draft&&document.activeElement===$('#caseName')&&first.ids[0]===book,'cancel replacement restores draft');
  dlg('caseSave');dlg('caseSeparate');ok(s.cases.length===2&&s.cases[1].name!==name&&s.cases[1].ids[0]===card&&first.ids[0]===book,'separate preserves first');
  save(name);dlg('caseUpdate');ok(first.ids[0]===book,'update awaits confirmation');dlg('caseConfirmUpdate');
  ok(s.cases.length===2&&s.cases[0]===first&&first.ids.length===1&&first.ids[0]===card&&front().fileId===card,'confirmed update keeps shortcut');
 });
 await runTest('photo picker',async()=>{
  const first='pictures|Вечер на озере.jpg';search(first);const original=front();search('downloads|Вечер на озере.jpg');dock('app:photo');
  const picks=$$('.pop .item');ok(picks.length===2&&picks.some(x=>x.textContent.includes('Загрузки')),'two paths from pin');
  picks.find(x=>x.textContent.includes('Фотографии')).click();ok(front()===original&&s.wins.length===2,'picker raises precise instance');
  doc('locate');ok(exTab(front()).path==='pictures'&&$('.front .exList .picked61')?.dataset.key61===first,'picker locates original');
 });
 await runTest('audio',async()=>{
  bar('quick');const label=()=>findA('sound',$('.pop')).textContent;
  const before=label();dlg('sound');ok(/демо/i.test(before)&&/демо/i.test(label())&&label()!==before,'sound marked before and after');
 });
 const result=document.createElement('pre');result.style.whiteSpace='pre-wrap';result.textContent=JSON.stringify({pass,fail});document.body.replaceChildren(result);
})();

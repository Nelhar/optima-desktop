(async()=>{
 const pass=[],fail=[],ok=(v,k)=>(v?pass:fail).push(k),pause=ms=>new Promise(r=>setTimeout(r,ms));
 const frame=$('#studio'),paint=()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
 const size=w=>frame.style.cssText=`width:${w}px;height:738px;right:auto;bottom:auto`;
 const hit=(root,a)=>{const container=$(root),b=container&&findA(a,container);if(!b||b.disabled)throw Error('missing '+root+' '+a);b.click()};
 const bar=a=>hit('.sys',a),dlg=a=>hit('.pop',a),doc=a=>hit('.front',a),dock=a=>hit('.dock',a);
 const type=(el,text)=>{el.focus();el.value=text;el.dispatchEvent(new Event('input',{bubbles:true}))};
 const test=async(id,fn)=>{try{size(1280);pop='';model=base();group=pos=0;spaces=[space()];s=spaces[0];query='';night=false;history5=[];allApps=false;render();await paint();await fn()}catch(e){fail.push(id+': '+e.message)}};
 const start=()=>{bar('windows');dlg('receipt:0')};
 const file=()=>$('.front input[data-criterion="1"]');
 const check=()=>{doc('tool');hit('.front .helper','consent');hit('.front .helper .inside','allow')};
 const escape=()=>document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));
 await test('compare',async()=>{
  start();const dec=front();ok($('.front .sum').textContent===amount(5100)&&!dec.tool,'total first');doc('bookmark:1');doc('compare');escape();ok(!s.pair&&!win('pdf1')&&front()===dec,'cancel compare');
  doc('compare');dlg('compareWith:1');ok($$('.joined').length===2&&!!s.pair&&win('pdf1')?.doc===1,'compare two');
  size(700);await paint();doc('month:1');ok(front().doc===1&&!!s.pair,'narrow November');doc('month:0');ok(front()===dec&&dec.bookmark===1,'narrow December');
  size(1280);await paint();ok($$('.joined').length===2,'pair again');doc('split');ok(!s.pair&&front()===dec,'back to source');
  bar('windows');dlg('resume:pdf');ok(document.activeElement.dataset.a==='bookmark:1','return to mark');
 });
 // The embedded preview can be visible while the chat owns keyboard focus.
 // Request a genuine activation: .focus() alone then changes activeElement silently.
 if(!document.hasFocus())await new Promise(resolve=>{
  const button=document.createElement('button');button.textContent='Начать проверку фокуса';
  button.style.cssText='position:fixed;inset:30% auto auto 15%;z-index:10000;background:white;color:black;padding:20px';
  button.onclick=()=>{button.remove();resolve()};document.body.append(button);
 });
 ok(document.hasFocus(),'active document');
 const trace=[];
 const logFocus=(phase,el)=>trace.push([phase,document.hasFocus(),document.activeElement===el,el.getClientRects().length,front()?.k,front()?.review,el.closest('.window')?.owner?.k,document.activeElement.dataset.a]);
 await test('focused month',async()=>{
  start();doc('compare');dlg('compareWith:1');
  const mark=findA('bookmark:1',$('[data-win="pdf1"]'));
  mark.addEventListener('focusin',()=>logFocus('evt',mark));mark.focus();logFocus('initial',mark);ok(document.activeElement===mark&&mark.getClientRects().length,'November reachable');
  size(650);await paint();ok(front().doc===1&&document.activeElement===mark&&mark.getClientRects().length&&!!findA('month:0',$('.front')),'November focused narrow');
  logFocus('narrow',mark);size(1280);await paint();ok(document.activeElement===mark&&front().doc===1,'November focused wide');
 });
 await test('focused cell',async()=>{
  bar('start');dlg('app:chart');doc('tool');const cell=file();type(cell,'Нужна проверка');cell.setSelectionRange(1,5,'backward');
  const editing=()=>document.activeElement===cell&&cell.getClientRects().length&&cell.value==='Нужна проверка'&&cell.selectionStart===1&&cell.selectionEnd===5&&cell.selectionDirection==='backward';
  logFocus('book',cell);ok(editing()&&$('.front .helper').clientWidth>0,'book side by side');size(510);await paint();logFocus('thin',cell);
  ok(editing()&&findA('paper',$('.front')).getAttribute('aria-pressed')==='true','book focused narrow');
  size(1280);await paint();ok(editing(),'book focused wide');
 });
 await test('case',async()=>{
  start();bar('start');dlg('app:chart');const sheet=front(),dec=win('pdf');dock('bundle');type($('#caseName'),'Бюджет <А>');escape();ok(!$('.dock [data-a^="caseOpen:"]')&&front()===sheet,'cancel bundle');
  dock('bundle');type($('#caseName'),'Бюджет <А>');dlg('caseSave');const action=$('.dock [data-a^="caseOpen:"]').dataset.a;
  const saved=findA(action,$('.dock'));ok(saved.textContent.includes('Бюджет <А>')&&saved.getAttribute('aria-label').includes('Бюджет <А>'),'literal case name');
  doc('close');doc('close');ok(!win('pdf')&&!win('chart'),'closed independently');dock(action);
  ok(!!win('pdf')&&!!win('chart')&&!win('chart').tool&&win('pdf')!==dec&&win('chart')!==sheet,'case reopens both');
  const kept=[...s.wins];bar('windows');dlg(action.replace('caseOpen:','caseDrop:'));ok(!$('.dock [data-a^="caseOpen:"]')&&kept.every(w=>s.wins.includes(w)),'dissolve only');
 });
 await test('appearance',async()=>{
  hit('.shortcuts','downloads');type($('.front .exQuery'),'Вечер');$('.front .exList .exRow').click();const explorer03=front();
  for(const [id,height] of [['B',32],['A',40]]){
   bar('settings');dlg('skin:'+id);if(pop)dlg('hide');
   ok(front()===explorer03&&$('.front .exQuery').value==='Вечер'&&!!$('.front .picked61'),'preserve '+id);
   ok(Math.abs($('.front .exList .exRow').getBoundingClientRect().height-height)<1,'density '+id);
   for(const a in edges)for(const b in edges){model.sys=a;model.dock=b;front().max=true;render();const [x,y,z]=['.sys','.dock','.front'].map(q=>$(q).getBoundingClientRect());const apart=(a,b)=>a.right<=b.left+1||b.right<=a.left+1||a.bottom<=b.top+1||b.bottom<=a.top+1;
    if(![x,y,z].every(t=>t.width>0&&t.height>0)||!apart(x,y)||!apart(x,z)||!apart(y,z))throw Error('edges '+[id,a,b].join('/'))}
   pass.push('edges '+id);
  }
 });
 await test('icon',async()=>{
  const iconPath=q=>[...$(q+' [data-symbol="mail"] svg').querySelectorAll('path,circle,rect,line,polyline,polygon,ellipse')].map(e=>e.outerHTML).join('');
  const context=()=>findA('app:mail',$('.dock')).dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}));
  const mono=iconPath('.dock');context();dlg('individual:original');const color=iconPath('.dock');ok(color!==mono,'only mail changed');
  bar('start');ok(iconPath('#results')===color,'start icon');type($('#search'),'Почта');ok(iconPath('#results')===color,'search icon');escape();context();dlg('individual:auto');ok(iconPath('.dock')===mono,'restore mail');
 });
 await test('proposal',async()=>{
  bar('start');dlg('app:chart');check();await pause(1300);const pane=$('.front .helper .inside');ok(/предлага|предлож|заполнить/i.test(pane.textContent)&&/повтор/i.test(pane.textContent)&&file().value==='','explain only');
  hit('.front .helper .inside','cite:1');ok(!!$('.front [data-row="1"].cite'),'to criterion');
 });
 await test('exact photo',async()=>{
  for(const dir of ['pictures','downloads']){
   bar('search');type($('#search'),'Вечер');const id=dir+'|Вечер на озере.jpg';
   $$('#results button').find(b=>b.dataset.key61===id).click();doc('locate');
   ok(exTab(front()).path===dir&&$('.front .exList .picked61')?.dataset.key61===id,'located '+dir);
  }
 });
 await test('revoke',async()=>{
  start();check();bar('windows');dlg('receipt:1');check();bar('windows');dlg('app:pdf');hit('.front .helper .inside','dismiss');await pause(1300);
  ok(front().doc===0&&!front().tool&&!front().result&&win('pdf1').result?.warning,'revoke only December');
 });
 await test('late reply',async()=>{
  start();check();bar('windows');dlg('receipt:1');check();bar('windows');dlg('app:pdf');doc('close');start();await pause(1300);
  ok(!front().result&&!front().tool&&win('pdf1').result?.warning,'late reply isolated');
 });
 const pre=document.createElement('pre');pre.style.whiteSpace='pre-wrap';pre.textContent=JSON.stringify({pass,fail,trace:fail.length?trace:undefined});document.body.replaceChildren(pre);
})();

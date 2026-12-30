;(async()=>{
 const pass=[],fail=[];
 const check=(id,value)=>(value?pass:fail).push(id);
 const need=(value,what)=>{if(!value)throw Error(what);return value};
 const groupId='1',mail='mail',neighbor='calendar',apps=[mail,neighbor];
 const boundary='<island-04>&"'+'Ж'.repeat(15); // 28 characters, including literal HTML and attribute delimiters.
 const groups=()=>$$('.dock .group[data-group]');
 const island=id=>$(`.dock .group[data-group="${id}"]`);
 const pins=g=>$$('button[data-id]',g).map(b=>[b.dataset.id,b.dataset.app,b.dataset.a]);
 const order=()=>JSON.stringify(groups().map(g=>[g.dataset.group,pins(g)]));
 const namesOnDock=()=>JSON.stringify(groups().map(g=>[g.dataset.group,g.getAttribute('aria-label')]));
 const label=id=>island(id)?.querySelector('.groupLabel');
 const actionNode=(root,a)=>$(root)?.querySelector(`button[data-a="${a}"]`);
 const exposed=el=>!!(el&&el.getClientRects().length&&getComputedStyle(el).visibility==='visible');
 const available=el=>exposed(el)&&!el.disabled&&!el.closest('[inert]');
 const tap=(root,a)=>{
   const el=actionNode(root,a);
   need(available(el)&&el,`${root} ${a}`).click();
 };
 const bar=a=>tap('.sys',a),dlg=a=>tap('.pop',a);
 const key=(el,k,options={})=>el.dispatchEvent(new KeyboardEvent('keydown',{
   key:k,bubbles:true,cancelable:true,...options
 }));
 const escape=()=>key(document.activeElement,'Escape');
 const settings=()=>{
   if(!$('.pop.settings'))bar('settings');
   return need($('.pop.settings'),'Панели и острова');
 };
 const doneSettings=()=>{if($('.pop.settings'))dlg('hide')};
 const select=(name,value)=>{
   const el=need($(`.pop.settings select[data-s="${name}"]`),`select ${name}`);
   el.value=value;need(el.value===value,`${name}=${value}`);
   el.dispatchEvent(new Event('change',{bubbles:true}));
 };
 const input=(el,value)=>{
   need(available(el)&&!el.readOnly,'редактируемое поле');
   el.focus();el.value=value;el.dispatchEvent(new Event('input',{bubbles:true}));
 };
 const rename=value=>{input($('#groupName'),value);dlg('rename')};
 const groupToggle=()=>actionNode('.pop.settings','groupLabel');
 const pressed=el=>el?.getAttribute('aria-pressed');
 const captionOf=el=>(el.getAttribute('aria-label')||el.textContent).trim();
 const dockEdge=()=>$('.dock')?.dataset.edge;
 const skin=()=>$('.desk')?.dataset.skin;
 const moveDock=edge=>{tap('.dock','edge:dock');dlg('place:dock:'+edge)};
 const dockApp=id=>need(island(groupId)?.querySelector(`button[data-id="${id}"][data-a="app:${id}"]`),`закреплено ${id} в острове ${groupId}`);
 const criterion=()=>$('.front[data-win="chart"] [data-criterion="1"]');
 const edited='Правка остаётся';
 const stableUi=()=>JSON.stringify([skin(),dockEdge(),$('.sys')?.dataset.edge,order(),namesOnDock(),
   $('.front')?.dataset.win,criterion()?.value]);
 const book=()=>{bar('start');dlg('app:chart');input(criterion(),edited)};

 const box=el=>exposed(el)?el.getBoundingClientRect():null;
 const positive=r=>r?.width>1&&r.height>1;
 const appSizes=()=>apps.map(id=>dockApp(id).getBoundingClientRect());
 const sameSizes=(before,after)=>before.every(({width,height},i)=>
   Math.abs(width-after[i].width)<=1&&Math.abs(height-after[i].height)<=1);
 const within=(a,b)=>a.left>=b.left-1&&a.right<=b.right+1&&a.top>=b.top-1&&a.bottom<=b.bottom+1;
 const apart=(a,b)=>a.right<=b.left+1||b.right<=a.left+1||a.bottom<=b.top+1||b.bottom<=a.top+1;
 function panelGeometry(edge){
   const [dock,sys,work,desk]=['.dock','.sys','.work','.desk'].map(q=>box($(q)));
   const vertical=edge==='left';
   const parts=[actionNode('.dock','edge:dock'),...groups()].map(box);
   return dockEdge()===edge&&$('.dock').getAttribute('aria-orientation')===(vertical?'vertical':'horizontal')&&
     [dock,sys,work,desk,...parts].every(positive)&&within(dock,desk)&&Math.abs(dock[edge]-desk[edge])<=1&&
     apart(dock,sys)&&apart(dock,work)&&parts.every((r,i)=>within(r,dock)&&parts.slice(0,i).every(p=>apart(p,r)));
 }
 function labelGeometry(edge){
   const el=label(groupId),r=box(el),g=box(island(groupId));
   if(!panelGeometry(edge)||![r,g].every(positive)||!within(r,g))return false;
   const buttons=$$('button[data-id]',island(groupId)).map(box);
   return buttons.length===apps.length&&buttons.every((p,i)=>positive(p)&&within(p,g)&&apart(p,r)&&
     buttons.slice(0,i).every(b=>apart(p,b)));
 }
 function clipped(el){
   if(!el)return false;
   const css=getComputedStyle(el),clips=v=>v==='hidden'||v==='clip';
   return (el.clientWidth>0&&el.scrollWidth>el.clientWidth+1&&clips(css.overflowX))||
     (el.clientHeight>0&&el.scrollHeight>el.clientHeight+1&&clips(css.overflowY));
 }
 const onlyLabel=(text)=>{
   const node=label(groupId),g=island(groupId);
   return exposed(node)&&node.textContent===text&&node.getAttribute('title')===text&&
     g.getAttribute('aria-label')===text&&!g.querySelector('island-04')&&$$('.dock .group .groupLabel').length===1;
 };
 function fresh(){
   const studio=need($('#studio'),'#studio');
   clearTimeout(flashTimer);$('#status').textContent='';
   model=base();group=pos=0;spaces=[space()];s=spaces[0];history5=[];
   pop=query=focusBack=focusArea='';remove=-1;night=allApps=false;
   studio.style.cssText='width:1280px;height:738px;right:auto;bottom:auto';
   render();
 }
 async function scenario(id,run){
   try{fresh();await run()}catch(error){fail.push(`${id}: ${error.message}`)}
 }

 // Existing rename, Esc, edge and undo are positive controls on 03.1.
 await scenario('control.island',()=>{
   book();dockApp(mail);dockApp(neighbor);
   const initialOrder=order();
   check('control.island.left.geometry',panelGeometry('left'));
   check('island.groupLabel.initially.not-rendered',!$('.dock .group .groupLabel'));
   settings();select('group',groupId);
   check('control.island.name.field.boundary',$('#groupName')?.maxLength===boundary.length);
   rename(boundary);
   check('control.island.rename.literal',island(groupId)?.getAttribute('aria-label')===boundary&&
     !island(groupId)?.querySelector('island-04')&&order()===initialOrder);
   const before=stableUi();
   input($('#groupName'),'Несохранённое имя');escape();
   check('control.island.escape.keeps.applied.state',!$('.pop')&&stableUi()===before&&criterion()?.value===edited);
   moveDock('top');
   check('control.island.top.geometry',panelGeometry('top'));
   const grip=actionNode('.dock','edge:dock');
   key(need(grip,'панель приложений'), 'z',{ctrlKey:true,code:'KeyZ'});
   check('control.island.edge.undo.keeps.name.pins.book',stableUi()===before&&panelGeometry('left'));
 });

 await scenario('island.groupLabel',()=>{
   book();dockApp(mail);dockApp(neighbor);
   const initialOrder=order(),initialSizes=appSizes(),name=island(groupId).getAttribute('aria-label');
   settings();select('group',groupId);
   const toggle=groupToggle();
   check('island.groupLabel.command',available(toggle));
   if(!available(toggle))return; // Expected RED on 03.1, not a dereference error.
   check('island.groupLabel.command.text',captionOf(toggle)==='Показывать название');
   check('island.groupLabel.off.by.default',pressed(toggle)==='false'&&!$('.dock .group .groupLabel'));
   dlg('groupLabel');settings();
   check('island.groupLabel.on.for.selected.group',pressed(groupToggle())==='true'&&onlyLabel(name)&&order()===initialOrder);
   select('group','0');
   check('island.groupLabel.other.group.stays.off',pressed(groupToggle())==='false'&&onlyLabel(name));
   select('group',groupId);
   check('island.groupLabel.selection.roundtrip',pressed(groupToggle())==='true'&&onlyLabel(name));
   const beforeRename=stableUi();
   rename(boundary);
   check('island.groupLabel.rename.literal.and.full.title',onlyLabel(boundary)&&order()===initialOrder);
   dlg('undo');settings();select('group',groupId);
   check('island.groupLabel.rename.undo.keeps.enabled.and.other.state',pressed(groupToggle())==='true'&&
     onlyLabel(name)&&stableUi()===beforeRename);
   rename(boundary);
   const beforeDraft=stableUi();
   input($('#groupName'),'Черновик без подтверждения');escape();
   check('island.groupLabel.escape.keeps.caption.and.other.state',!$('.pop')&&onlyLabel(boundary)&&
     stableUi()===beforeDraft&&criterion()?.value===edited);

   check('island.groupLabel.A.left.geometry',skin()==='A'&&labelGeometry('left')&&clipped(label(groupId))&&
     sameSizes(initialSizes,appSizes()));
   settings();dlg('skin:B');doneSettings();
   check('island.groupLabel.B.left.geometry',skin()==='B'&&onlyLabel(boundary)&&labelGeometry('left')&&clipped(label(groupId)));
   const beforeMove=stableUi();
   moveDock('top');
   check('island.groupLabel.B.top.geometry',skin()==='B'&&onlyLabel(boundary)&&labelGeometry('top')&&clipped(label(groupId)));
   settings();dlg('undo');doneSettings();
   check('island.groupLabel.edge.undo.keeps.caption.and.other.state',onlyLabel(boundary)&&stableUi()===beforeMove&&labelGeometry('left'));
   moveDock('top');settings();dlg('skin:A');doneSettings();
   check('island.groupLabel.A.top.geometry',skin()==='A'&&onlyLabel(boundary)&&labelGeometry('top')&&clipped(label(groupId)));

   settings();select('group',groupId);
   const beforeOff=stableUi(),beforeOffSizes=appSizes();
   dlg('groupLabel');settings();
   check('island.groupLabel.toggle.off.only.removes.caption',pressed(groupToggle())==='false'&&
     !$('.dock .group .groupLabel')&&stableUi()===beforeOff&&panelGeometry('top')&&sameSizes(beforeOffSizes,appSizes()));
   dlg('undo');settings();select('group',groupId);
   check('island.groupLabel.toggle.undo.only.restores.caption',pressed(groupToggle())==='true'&&
     onlyLabel(boundary)&&stableUi()===beforeOff&&labelGeometry('top')&&order()===initialOrder);
 });

 // Rasterize the actual inline SVG in each identified entry, with a neutral currentColor.
 // Normalize dimensions only for comparison; no reference is generated from a mode flag.
 function svgOf(entry,id){
   const svg=need(entry?.querySelector(`[data-symbol="${id}"] svg`),`SVG ${id}`);
   const clone=svg.cloneNode(true);
   clone.setAttribute('width','48');clone.setAttribute('height','48');
   clone.style.color='black';
   return new XMLSerializer().serializeToString(clone);
 }
 async function raster(svg){
   const image=new Image(),canvas=document.createElement('canvas');canvas.width=canvas.height=48;
   image.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(svg);
   await image.decode();
   const ctx=canvas.getContext('2d');ctx.drawImage(image,0,0);
   const rgba=ctx.getImageData(0,0,48,48).data;
   let ink=0,chroma=0,mask='';
   for(let i=0;i<rgba.length;i+=4){
     const solid=rgba[i+3]>100;
     mask+=solid?'1':'0';
     if(!solid)continue;
     ink++;
     if(Math.max(rgba[i],rgba[i+1],rgba[i+2])-Math.min(rgba[i],rgba[i+1],rgba[i+2])>24)chroma++;
   }
   return {ink,chroma,mask,rgba};
 }
 const same=(a,b)=>a.ink>0&&b.ink>0&&a.rgba.every((v,i)=>v===b.rgba[i]);
 const surfaces=['dock','start','search'];
 async function renderedIcons(){
   const icons=Object.fromEntries(surfaces.map(surface=>[surface,{}]));
   for(const id of apps)icons.dock[id]=svgOf(dockApp(id),id);
   bar('start');need($('.pop.start')?.getAttribute('aria-label')==='Пуск','Пуск');
   for(const id of apps)icons.start[id]=svgOf(actionNode('#results .tiles','app:'+id),id);
   dlg('hide');
   bar('search');need($('.pop.start')?.getAttribute('aria-label')==='Поиск','Поиск');
   for(const [id,term] of [[mail,'Почта'],[neighbor,'Календарь']]){
     input($('#search'),term);
     icons.search[id]=svgOf(actionNode('#results','app:'+id),id);
   }
   dlg('hide');
   await Promise.all(surfaces.flatMap(surface=>apps.map(async id=>{
     icons[surface][id]=await raster(icons[surface][id]);
   })));
   return icons;
 }
 const menu=(route)=>{
   const el=dockApp(mail);
   if(route==='shift-f10'){
     el.focus();
     need(document.activeElement===el,'фокус на закреплённой Почте');
     key(el,'F10',{shiftKey:true,code:'F10'});
   }else{
     el.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,button:2}));
   }
   return !!$('.pop .labIdentity [data-symbol="mail"]');
 };
 const chooseIndividual=mode=>{
   dlg('individual:'+mode);
   if($('.pop .labIdentity [data-symbol="mail"]'))dlg('hide');
 };
 const originalLook=()=>{settings();dlg('lab');dlg('look:original')};

 await scenario('icon.individual.mail',async()=>{
   const beforeOrder=order();
   const mono=await renderedIcons();
   originalLook();
   check('control.icon.lab.original.selected',pressed(actionNode('.pop.lab','look:original'))==='true');
   dlg('applyLook');doneSettings();
   const original=await renderedIcons();
   for(const surface of surfaces)for(const id of apps){
     check(`control.icon.${id}.${surface}.mono-vs-original`,mono[surface][id].ink>0&&
       mono[surface][id].chroma===0&&original[surface][id].chroma>0&&!same(mono[surface][id],original[surface][id]));
   }
   check('control.icon.original.keeps.pin.order.and.ids',order()===beforeOrder);

   let hasMono=true;
   for(const route of ['shift-f10','right-click']){
     const opened=menu(route);
     check(`control.icon.mail.${route}.opens.mail.menu`,opened);
     const auto=actionNode('.pop','individual:auto');
     check(`control.icon.mail.${route}.original.and.auto`,opened&&
       available(actionNode('.pop','individual:original'))&&available(auto)&&pressed(auto)==='true');
     const button=opened&&actionNode('.pop','individual:mono');
     const exists=available(button);
     check(`icon.mail.${route}.individual:mono.command`,exists);
     if(exists)check(`icon.mail.${route}.individual:mono.text`,captionOf(button)==='Всегда моно');
     hasMono=hasMono&&exists;
     if($('.pop'))escape();
   }
   if(!hasMono)return; // The original menu remains an independent control on 03.1.

   need(menu('shift-f10'),'меню Почты для «Всегда моно»');chooseIndividual('mono');
   const changed=await renderedIcons();
   for(const surface of surfaces){
     check(`icon.mail.${surface}.matches.mono.not.original`,same(changed[surface].mail,mono[surface].mail)&&
       !same(changed[surface].mail,original[surface].mail));
     check(`icon.calendar.${surface}.keeps.original.color`,same(changed[surface].calendar,original[surface].calendar)&&
       changed[surface].calendar.chroma>0);
   }
   check('icon.mail.mono.keeps.pin.order.and.ids',order()===beforeOrder);
   need(menu('right-click'),'меню Почты для «Как у всех»');chooseIndividual('auto');
   const restored=await renderedIcons();
   for(const surface of surfaces)for(const id of apps){
     check(`icon.${id}.${surface}.auto.restores.original`,same(restored[surface][id],original[surface][id])&&
       restored[surface][id].chroma>0);
   }
   check('icon.mail.auto.keeps.pin.order.and.ids',order()===beforeOrder);
 });

 await scenario('catalog.original.north-orbit',async()=>{
   originalLook();
   const [north,orbit]=await Promise.all(['north','orbit'].map(id=>
     raster(svgOf(actionNode('.pop.lab .labGrid','sample:'+id),id))));
   check('catalog.original.north.nonempty.and.colored',north.ink>0&&north.chroma>0);
   check('catalog.original.orbit.nonempty.and.colored',orbit.ink>0&&orbit.chroma>0);
   check('catalog.original.north-orbit.distinct.silhouettes',north.ink>0&&orbit.ink>0&&north.mask!==orbit.mask);
 });

 clearTimeout(flashTimer);
 const pre=document.createElement('pre');
 pre.style.cssText='margin:16px;max-height:calc(100vh - 32px);overflow:auto;white-space:pre-wrap;overflow-wrap:anywhere';
 pre.textContent=JSON.stringify({pass,fail});
 document.body.replaceChildren(pre);
})();

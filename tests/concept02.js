(async()=>{
 const pass=[],fail=[],ok=(v,k)=>(v?pass:fail).push(k);
 const tap=(root,a)=>{let b=findA(a,$(root));if(!b)throw Error(root+' '+a);b.click()};
 const key=(key,options={})=>document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true,cancelable:true,...options}));
 try{
 await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
 tap('.sys','start');tap('.pop','app:chart');
 const field=()=>$('.front input[data-criterion="1"]');
 field().focus();field().value='Код подтверждён';field().dispatchEvent(new Event('input',{bubbles:true}));
 tap('.dock','edge:dock');tap('.pop','place:dock:top');
 ok(model.dock==='top'&&document.activeElement.dataset.a==='edge:dock','grip focus');
 key('z',{ctrlKey:true,code:'KeyZ'});
 ok(model.dock==='left','panel undone');ok(field().value==='Код подтверждён','book unchanged');
 key('я',{ctrlKey:true,code:'KeyZ'});ok(field().value==='Код подтверждён','empty panel undo isolated');
 tap('.dock','edge:dock');tap('.pop','place:dock:top');findA('tool',$('.front')).focus();key('я',{ctrlKey:true,code:'KeyZ'});
 ok(field().value===''&&model.dock==='top','book undo isolated');
 ok(!!findA('windows',$('.sys')),'window list');
 tap('.sys','start');tap('.pop','app:tasks');
 ok($('.front').textContent.includes('Ctrl+Shift+Esc'),'native shortcut');
 let observed=false;document.addEventListener('keydown',()=>observed=true,{once:true});
 ok(key('Escape',{ctrlKey:true,shiftKey:true})&&observed,'system shortcut not intercepted');
 const bar=a=>tap('.sys',a),dlg=a=>tap('.pop',a),doc=a=>tap('.front',a);
 ok(Object.keys(names).length>=30,'mixed app set');
 ok(!$('.front .charges')&&$('.front').textContent.includes('недоступно'),'not a fake process manager');
 doc('summary');doc('ram');ok($('.front .charges').textContent.includes('620'),'separate summary');
 bar('settings');$('.pop details summary').click();dlg('bring:tasks');dlg('hide');ok($$('.dock [data-id="tasks"]').length===1,'pin without duplicate');
 doc('close');tap('.dock','app:tasks');ok(!!$('.front .taskIntro')&&!$('.front .charges'),'pinned system entry');
 bar('quick');dlg('app:tasks');ok(!!$('.front .taskIntro')&&!$('.front .charges'),'quick system entry');
 bar('search');const q=$('#search');q.value='Диспетчер';q.dispatchEvent(new Event('input',{bubbles:true}));tap('#results','app:tasks');ok(!!$('.front .taskIntro')&&!$('.front .charges'),'search system entry');query='';
 bar('settings');dlg('lab');ok($$('.labGrid button').length===32,'32 samples');dlg('look:accent');key('Escape');
 ok(model.mono&&document.activeElement.dataset.a==='lab','cancel preview');dlg('lab');dlg('look:accent');dlg('applyLook');
 ok(!model.mono&&model.style==='accent','apply');dlg('undo');ok(model.mono,'undo');dlg('hide');
 const raster=async svg=>{
   const img=new Image(),c=document.createElement('canvas');c.width=c.height=48;
   img.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(svg.outerHTML);await img.decode();
   const g=c.getContext('2d');g.drawImage(img,0,0,48,48);let pixels=g.getImageData(0,0,48,48).data,mask='',color=0;
   for(let i=0;i<pixels.length;i+=4){mask+=pixels[i+3]>100?'1':'0';if(pixels[i+3]>80&&Math.max(...pixels.slice(i,i+3))-Math.min(...pixels.slice(i,i+3))>24)color++}
   return {mask,color};
 };
 bar('settings');dlg('lab');let mono;
 for(const mode of ['mono','accent','original','mono']){
   dlg('look:'+mode);let svgs=$$('.labGrid svg'),masks=await Promise.all(svgs.map(raster));
   ok(new Set(masks.map(x=>x.mask)).size===32&&masks.every(x=>x.mask.includes('1')),mode+' distinct rasters');
   const bad=appIDs.filter((k,i)=>mode==='mono'?masks[i].color:!masks[i].color);
   ok(!bad.length,mode+' ink '+bad.join(','));
   if(mode==='mono'){const now=masks.map(x=>x.mask).join('');if(mono)ok(now===mono,'restored masks');mono=now}
 }
 const taskPath='M5.3 12.5H8l2-4.4 2.3 5.9 2.7-4.5h3.7M12 17.2v3.4m-4 0h8';
 const hasPulse=node=>!!node?.querySelector(`path[d="${taskPath}"]`);
 ok(hasPulse($('.labGrid [data-symbol="tasks"]'))&&!hasPulse($('.labGrid [data-symbol="mail"]')),'pulse reference and negative');
 dlg('hide');dlg('hide');
 ok(['.shortcuts','.dock','.front .title','.running'].every(q=>hasPulse($(q+' [data-symbol="tasks"]'))),'task identity');
 bar('start');dlg('app:mail');doc('receipt');doc('save');doc('tool');doc('consent');doc('allow');await new Promise(r=>setTimeout(r,1200));
 tap('.front .helper','cite:1');doc('bookmark:1');const dec=front();bar('windows');dlg('receipt:1');const nov=front();
 ok(dec.bookmark===1&&nov.bookmark===undefined&&!$('.front .bookmarked'),'explicit place isolated');
 bar('windows');dlg('resume:pdf');ok(front()===dec&&document.activeElement.dataset.a==='bookmark:1','return to exact marked line');bar('windows');dlg('app:pdf1');
 ok(dec!==nov&&nov.doc===1&&!nov.fav&&!nov.result,'separate months');
 bar('windows');dlg('pair');key('Escape');ok(!s.pair&&front()===nov,'pair cancelled');
 bar('windows');dlg('pair');dlg('join');ok($$('.joined').length===2,'pair');
 const [l,r]=['pdf','pdf1'].map(k=>$(`[data-win="${k}"]`).getBoundingClientRect());ok(l.right<=r.left,'no overlap');
 doc('split');bar('windows');dlg('app:pdf');ok(front()===dec&&dec.fav&&dec.result&&!s.pair&&$('.front .cite')?.textContent.includes('Отопление'),'December restored');
 doc('min');ok($('.running [data-a="app:pdf"]').classList.contains('rest'),'minimized state');
 for(const edge of Object.keys(edges)){model.sys=model.dock=edge;render();bar('windows');ok(!!findA('app:pdf',$('.pop'))&&!!findA('app:pdf1',$('.pop')),edge+' window list');key('Escape');ok(document.activeElement.dataset.a==='windows',edge+' focus')}
 }catch(e){fail.push(String(e)+e.stack?.slice(0,200))}
 document.body.innerHTML='<pre style="white-space:pre-wrap"></pre>';document.querySelector('pre').textContent=JSON.stringify({pass,fail});
})();

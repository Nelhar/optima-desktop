;(async()=>{
const pass=[],fail=[],trace=[];const ok=(v,n)=>(v?pass:fail).push(n);
const select=a=>document.querySelector(a),btn=(root,a)=>select(`${root} [data-a="${a}"]`);
const route=(root,a)=>{const b=btn(root,a);if(!b||b.closest('[inert]')||b.disabled||!b.getClientRects().length)throw Error('missing '+a+' at '+root);b.click()};
const bar=a=>route('.sys',a),popCmd=a=>route('.pop',a),active=()=>select('.window.front')?.owner,cell=()=>select('[data-win="chart"] [data-criterion="1"]'),query=()=>select('[data-win="folder"] .exQuery');
const focus=()=>document.activeElement,key=k=>focus().dispatchEvent(new KeyboardEvent('keydown',{key:k,bubbles:true,cancelable:true}));
function write(el,v){el.focus();el.value=v;el.dispatchEvent(new Event('input',{bubbles:true}));el.setSelectionRange(1,4,'backward')}
const paint=()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
async function width(w){select('#studio').style.cssText=`width:${w}px;height:738px;right:auto;bottom:auto`;await paint()}
const start=document.createElement('button');start.style.cssText='position:fixed;top:15px;left:80px;background:white;z-index:30000';start.textContent='Два стола';document.body.append(start);await new Promise(r=>start.onclick=r);start.remove();
try{
route('.shortcuts','downloads');const folder=active();write(query(),'Вечер');select('.front .exRow').click();const picked=select('.picked61').dataset.key61;
bar('start');popCmd('app:chart');const book=active();write(cell(),'Задача про критерии');
bar('windows');popCmd('near');ok(focus()===btn('.pop','nearWith:folder'),'picker.focus');key('Enter');await paint();
const pair=()=>select('[data-win="chart"]')?.owner===book&&select('[data-win="folder"]')?.owner===folder&&document.querySelectorAll('.nearWindow').length===2;
const preserved=()=>pair()&&query().value==='Вечер'&&select('.picked61')?.dataset.key61===picked&&cell().value==='Задача про критерии';
ok(preserved(),'pair.originals');
await width(510);btn('.nearTabs','nearTab:chart').focus();key('ArrowRight');ok(active()===book&&focus()===btn('.nearTabs','nearTab:folder'),'tabs.arrow-only');key('Enter');await paint();ok(active()===folder&&!!focus().closest('.front')&&preserved(),'tabs.activate');
bar('spaces');popCmd('newSpace');ok(!select('.nearWindow')&&!select('.window'),'desktop.clean');bar('start');popCmd('app:chart');const separate=active();write(cell(),'Другой стол');ok(separate!==book,'desktop.distinct');
bar('spaces');popCmd('space:0');await paint();ok(active()===folder&&preserved(),'desktop.return');
route('.dock','edge:dock');popCmd('place:dock:bottom');await paint();ok(preserved()&&select('.dock').dataset.edge==='bottom'&&select('.sys').dataset.edge==='bottom','pair.common-edge');
bar('settings');popCmd('skin:B');popCmd('hide');await paint();ok(select('.desk').dataset.skin==='B'&&preserved(),'pair.skin');
await width(1280);ok(preserved()&&[...document.querySelectorAll('.nearWindow')].every(e=>e.clientHeight>0),'pair.wide');
route('.dock','app:mail');const other=active();ok(other.k==='mail'&&preserved(),'third.created');
bar('windows');popCmd('nearEnd');await paint();ok(active()===book&&focus()===cell()&&cell().selectionStart===1&&cell().selectionEnd===4&&cell().selectionDirection==='backward'&&cell().value==='Задача про критерии','end.focus+range');
ok(!select('.nearWindow')&&select('[data-win="mail"]')?.owner===other&&query().value==='Вечер'&&select('.picked61')?.dataset.key61===picked,'end.third+query+file');
bar('spaces');popCmd('space:1');await paint();ok(active()===separate&&cell()?.value==='Другой стол','second.untouched');
const mail=()=>select('.dock [data-id="mail"]');
const image=()=>mail().querySelector('svg').outerHTML;
const setIcon=mode=>{mail().dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}));popCmd('individual:'+mode)};
const setGlobal=mode=>{bar('settings');popCmd('lab');popCmd('look:'+mode);popCmd('applyLook');if(select('.pop'))popCmd('hide')};
const mono=image();setGlobal('original');const original=image();ok(mono!==original,'icon.control.global-change');
setIcon('original');setGlobal('mono');ok(image()===original,'icon.explicit-original-beats-default');
setIcon('auto');ok(image()===mono,'icon.auto-follows-mono');
}catch(e){fail.push(String(e));trace.push(e.stack)}
const result=document.createElement('pre');result.textContent=JSON.stringify({pass,fail,trace});document.body.replaceChildren(result);
})();

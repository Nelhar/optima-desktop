'use strict';
// Unmodified page. Browser input events, not synthetic DOM clicks or a hardware test.
module.exports=({cdp,js,point,key,click,capture,sleep,assert})=>{
  const cell='.front [data-criterion="1"]';
  const read=(selector,prop)=>js(`document.querySelector(${JSON.stringify(selector)})?.${prop}`);
  async function tap(selector){
    const [x,y]=await point(selector);await click(x,y);await sleep(85);
  }
  const cmd=(area,a)=>tap(`${area} [data-a="${a}"]`),sys=a=>cmd('.sys',a),popup=a=>cmd('.pop',a);
  async function book(){await sys('start');await popup('app:chart');await point(cell)}
  async function edit(){await tap(cell);await key('a',65,2,'KeyA');await cdp('Input.insertText',{text:'Правка 04'});assert.equal(await read(cell,'value'),'Правка 04')}
  async function size(width){await cdp('Emulation.setDeviceMetricsOverride',{width,height:800,deviceScaleFactor:1,mobile:false});await sleep(160)}
  return {
    async trustedUndo(){
      await book();const before=await read(cell,'value');await edit();
      await cmd('.front','max');await tap(cell);await key('z',90,2,'KeyZ');await sleep(100);
      assert.equal(await read(cell,'value'),before);return {restored:true};
    },
    async trustedNear(){
      await cmd('.shortcuts','downloads');await book();await edit();
      await sys('windows');await popup('near');await popup('nearWith:folder');
      await point(cell);assert.equal(await js(`document.querySelectorAll('.nearWindow').length`),2);
      await capture('near-wide');await size(510);await capture('near-narrow');
      await cmd('.nearTabs','nearTab:folder');await point('.front .exQuery');
      await cmd('.nearTabs','nearTab:chart');await point(cell);await size(1280);
      await sys('windows');await popup('nearEnd');await point(cell);
      assert.equal(await read(cell,'value'),'Правка 04');assert(await js(`document.activeElement.matches('${cell}')`));
      return {entryClicks:3,widths:[1280,510,1280],focus:true};
    },
    ...Object.fromEntries(['heldRevoke','heldSpace','heldClose','heldEnter'].map(name=>[name,async()=>{
      await book();await edit();await cmd('.front','tool');await cmd('.front .helper','consent');await cmd('.front .helper','allow');
      const keyboard=name==='heldSpace'||name==='heldEnter';
      const selector='.front .helper '+(name==='heldClose'?'.head':'.inside')+' [data-a="dismiss"]';
      const [x,y]=await point(selector);if(name!=='heldClose')assert.match(await read(selector,'textContent'),/Отозвать/);
      const state=`(()=>{const w=document.querySelector('.front').owner;return {tool:w.tool,hasResult:!!w.result,links:document.querySelectorAll('.front [data-a^="cite:"]').length}})()`;
      assert.equal((await js(state)).tool,'running');
      const k=name==='heldSpace'?{code:'Space',key:' ',windowsVirtualKeyCode:32}:{code:'Enter',key:'Enter',windowsVirtualKeyCode:13};
      if(keyboard){
        assert(await js(`document.activeElement.matches(${JSON.stringify(selector)})`),'revoke not focused');
        await cdp('Input.dispatchKeyEvent',{type:'keyDown',...k,text:k.code==='Space'?' ':'\r'});
      }else{
        await cdp('Input.dispatchMouseEvent',{type:'mouseMoved',x,y});
        await cdp('Input.dispatchMouseEvent',{type:'mousePressed',x,y,button:'left',buttons:1,clickCount:1});
      }
      const pressed=await js(state);
      if(keyboard)await cdp('Input.dispatchKeyEvent',{type:'keyDown',...k,autoRepeat:true,text:k.code==='Space'?' ':'\r'});
      await sleep(1350);const held=await js(state);
      if(keyboard)await cdp('Input.dispatchKeyEvent',{type:'keyUp',...k});
      else await cdp('Input.dispatchMouseEvent',{type:'mouseReleased',x,y,button:'left',clickCount:1});
      await sleep(120);const after=await js(state);
      assert([pressed,held,after].every(s=>!s.hasResult&&!s.links&&!s.tool),JSON.stringify({pressed,held,after}));
      assert.equal(await read(cell,'value'),'Правка 04');return {pressed,held,after};
    }])),
    ...Object.fromEntries(['heldChoose','heldRetry','heldAttach'].map(name=>[name,async()=>{
      await book();await cmd('.front','tool');
      const inside='.front .helper .inside';
      const state=()=>js(`(()=>{const w=document.querySelector('.front').owner;return {phase:w.tool,token:w.token,version:w.revision||1,snapshot:w.checkRevision??null,result:!!w.result,focus:document.activeElement.dataset.a}})()`);
      if(name==='heldRetry'){
        await cmd(inside,'consent');await cmd(inside,'allow');await sleep(1300);
        assert.equal((await state()).phase,'done');await edit();
        assert.equal((await state()).phase,'stale');await cmd('.front','tool');
      }
      if(name==='heldAttach')await cmd('.front .helper .head','dismiss');
      const before=await state(),attach=name==='heldAttach';
      assert.equal(before.focus,attach?'tool':'consent');
      const enter=(down,repeat=false)=>cdp('Input.dispatchKeyEvent',{type:down?'keyDown':'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13,autoRepeat:repeat,text:down?'\r':undefined});
      const trace=[];
      for(const [down,repeat] of [[true,false],[true,true],[true,true],[true,true],[false,false]]){
        await enter(down,repeat);trace.push(await state());
      }
      assert(trace.every(s=>s.phase===(attach?'pick':'consent')&&s.focus===(attach?'consent':'allow')&&s.token===before.token&&s.snapshot===before.snapshot&&!s.result),JSON.stringify({before,trace}));
      if(attach)await key('Enter',13);
      const prompt=await state();assert.equal(prompt.focus,'allow');assert.equal(prompt.token,before.token);
      // A separate physical gesture is necessary, and sufficient, for a single current snapshot.
      await enter(true);const start=await state();assert.equal(start.phase,'running');
      assert.equal(start.token,before.token+1);assert.equal(start.snapshot,prompt.version);
      await enter(true,true);const repeat=await state();await enter(false);assert.deepEqual(repeat,start);
      await sleep(1300);const done=await state();
      assert(done.result&&done.phase==='done'&&done.token===start.token&&done.snapshot===prompt.version);
      return {before,trace,start,repeat,done};
    }])),
    async islandKeyboard(){
      await sys('settings');
      const name='Очень длинное имя острова';
      await js(`document.querySelector('#groupName').scrollIntoView({block:'center'})`);
      await tap('#groupName');await key('a',65,2,'KeyA');await cdp('Input.insertText',{text:name});
      for(const a of ['rename','groupLabel']){
        await js(`document.querySelector('.pop [data-a="${a}"]').scrollIntoView({block:'center'})`);await popup(a);
      }
      await key('Escape',27);await sleep(100);
      assert.equal(await read('.dock .groupLabel','title'),name);
      for(let i=0;i<35&&!await js(`document.activeElement.matches('.dock [data-id="folder"]')`);i++)await key('Tab',9);
      assert(await js(`document.activeElement.matches('.dock [data-id="folder"]:focus-visible')`),'unreachable dock');
      assert.equal(await read('.tip','hidden'),false);assert((await read('.tip','textContent')).includes(name),'missing full island name on keyboard focus');
      return {keyboard:true};
    },
    async hitControl(){
      const target='.shortcuts [data-a="downloads"]';await point(target);
      await js(`(()=>{const mask=document.createElement('div');mask.id='testMask';mask.style.cssText='position:fixed;inset:0;z-index:2147483647';document.body.append(mask)})()`);
      await assert.rejects(point(target),/Unavailable/);await js('document.getElementById("testMask").remove()');await point(target);
      return {occludedRejected:true};
    }
  };
};

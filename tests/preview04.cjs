'use strict';
// Pipe the stdout of prepare03.py here. No server, extensions, user profile or open port.
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process'), {createHash}=require('node:crypto');
const {pathToFileURL}=require('node:url');
const sha=data=>createHash('sha256').update(data).digest('hex');
function checked(p){
  assert.match(p,/^[EF]:[\\/]/i); p=path.resolve(p);
  for(let q=p;path.dirname(q)!==q;q=path.dirname(q))assert(!fs.lstatSync(q).isSymbolicLink(),q);
  assert.equal(fs.realpathSync.native(p).toLowerCase(),p.toLowerCase());return p;
}
const root=checked(process.cwd()),out=checked(path.join(root,'target'));
assert.equal(path.dirname(__dirname),root);assert.match(root,/^F:/i);checked(process.execPath);
for(const key of ['TMPDIR','TMP','TEMP'])assert.equal(path.normalize(process.env[key]),out);
const chrome=checked(process.env.OPTIMA_CHROME);
const [source,...suites]=fs.readFileSync(0,'utf8').trim().split(/\r?\n/);
assert.match(source,/^Optima-Desktop-Concept-(03\.1|04)\.html [0-9a-f]{64}$/);
const [file,digest]=source.split(' '),html=checked(path.join(root,'prototypes',file));
assert.equal(sha(fs.readFileSync(html)),digest);assert(suites.length);
const seen=new Set(),pages=suites.map(name=>{
  const match=/^([a-zA-Z0-9]+)-([0-9a-f]{10})\.html$/.exec(name);assert(match,name);
  const [,suite,id]=match;assert(!seen.has(suite));seen.add(suite);
  const p=checked(path.join(out,name)),data=fs.readFileSync(p,'utf8');
  assert.equal(sha(data).slice(0,10),id);
  const split=data.split('\n;/* local tests */\n');assert.equal(split.length,2);
  const end=data.lastIndexOf('</script>');
  assert.equal(sha(split[0]+data.slice(end)),digest);
  const test=checked(path.join(root,'tests',suite+'.js'));
  let expected=fs.readFileSync(test,'utf8');
  if(suite==='regression'){
    // Independently verify the four compatibility edits in prepare03.py.
    expected=expected.replace('matrix.size===208','matrix.size===400')
      .replace("front().doc===1&&front().k==='pdf'","front().doc===1&&front().k==='pdf1'")
      .replace("!win('pdf')&&!$('.helper')","!win('pdf2')&&win('pdf')&&win('pdf1')&&!$('.helper')")
      .replace("desk('app:tasks');winTap('ram')","desk('app:tasks');winTap('summary');winTap('ram')");
    assert.equal(sha(expected.replace(/\r\n/g,'\n')),'c7e00f105299cc03151a6c5dc86c15e92fd15ce96c8e284c4aaf35ff56d00048','Unreviewed regression source');
    if(file.endsWith('-04.html')){
      expected=expected.replace("front()===pdf&&$('.cite')&&document.activeElement.dataset.a==='tool'",
        "front()===pdf&&!$('.front .cite,.front .helper')&&pdf.highlight===-1&&!pdf.result&&document.activeElement.dataset.a==='tool'&&readingRow04()")
        +'\n'+fs.readFileSync(checked(path.join(root,'tests','reading04.js')),'utf8');
    }
  }
  assert.equal(sha(data.slice(data.length-split[1].length,end)),sha(expected+'\n'),'Stale test: '+suite);
  return {suite,name,url:pathToFileURL(p).href};
});
const partial=process.argv.length===3&&process.argv[2]==='--partial';
assert(partial||process.argv.length===2,'Unknown arguments');
const full04=file.endsWith('-04.html')&&!partial;
const smoke=full04||process.env.OPTIMA_SMOKE==='1';
if(full04){
  const required='context03 concept03 concept02 acceptance regression stability031 journeys031 focus031 near04 island04 cross04 return04 consent04 boundaries04'.split(' ');
  assert.deepEqual([...seen].sort(),required.sort(),'Incomplete Concept 04 suite; use --partial for diagnostics only');
}
const run=fs.mkdtempSync(path.join(out,'run04-'));
const env={HOME:run,USERPROFILE:run,APPDATA:run,LOCALAPPDATA:run,TMP:run,TEMP:run,TMPDIR:run,PATH:path.dirname(chrome)};
const args=['--headless=new','--remote-debugging-pipe','--no-first-run','--no-default-browser-check','--disable-background-networking','--disable-sync','--disable-component-update','--disable-extensions','--disable-breakpad','--disable-crash-reporter','--disable-gpu','--disable-dev-shm-usage','--no-proxy-server','--host-resolver-rules=MAP * ~NOTFOUND','--disable-default-apps','--disable-features=OptimizationHints,MediaRouter','--metrics-recording-only','--window-size=1280,800',`--user-data-dir=${run}/profile`,`--disk-cache-dir=${run}/cache`,`--crash-dumps-dir=${run}/dumps`,'about:blank'];
const proc=spawn(chrome,args,{cwd:run,env,windowsHide:true,stdio:['ignore','ignore','pipe','pipe','pipe']});
let serial=0,buf='',session='',ending=false,stderr='',faults=[];
const pending=new Map(),sleep=ms=>new Promise(r=>setTimeout(r,ms));
proc.stderr.setEncoding('utf8').on('data',s=>{stderr=(stderr+s).slice(-600)});
function stop(err){if(!ending){ending=true;process.exitCode=1;console.error(String(err),stderr)}for(const p of pending.values())p.reject(err);pending.clear()}
proc.on('error',stop);proc.on('exit',code=>{if(!ending)stop(Error('Chrome exit '+code))});
for(const stream of [proc.stdio[3],proc.stdio[4]])stream.on('error',stop);
proc.stdio[4].setEncoding('utf8').on('data',s=>{
  buf+=s;let at;
  while((at=buf.indexOf('\0'))!==-1){const m=JSON.parse(buf.slice(0,at));buf=buf.slice(at+1);
    if(m.method==='Runtime.exceptionThrown')faults.push(m.params.exceptionDetails.exception?.description||m.params.exceptionDetails.text);
    if(m.method==='Runtime.consoleAPICalled'&&m.params.type==='error')faults.push('console.error');
    if(m.method==='Network.requestWillBeSent'&&/^(https?|wss?):/i.test(m.params.request.url))faults.push('external request');
    const p=pending.get(m.id);if(!p)continue;pending.delete(m.id);
    if(m.error)p.reject(Error(m.error.message));else p.resolve(m.result);
  }
});
function cdp(method,params={},sessionId=session){
  assert(!ending);const id=++serial;
  return new Promise((resolve,reject)=>{
    const t=setTimeout(()=>{pending.delete(id);reject(Error('CDP timeout: '+method))},15000);
    pending.set(id,{resolve:x=>{clearTimeout(t);resolve(x)},reject:x=>{clearTimeout(t);reject(x)}});
    proc.stdio[3].write(JSON.stringify({id,method,params,sessionId:sessionId||undefined})+'\0');
  });
}
async function js(expression){const r=await cdp('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});assert(!r.exceptionDetails,r.exceptionDetails?.text);return r.result.value}
async function click(x,y,count=1){
  await cdp('Input.dispatchMouseEvent',{type:'mouseMoved',x,y});
  for(let i=1;i<=count;i++)for(const type of ['mousePressed','mouseReleased'])await cdp('Input.dispatchMouseEvent',{type,x,y,button:'left',clickCount:i});
}
const regressionChecks=['tabs/search/network','disconnect/reconnect/mtp','explorer reflow','nested search/keyboard/photo',
  'language placements 48','language/selection/input','desktop selection/menu/keyboard','marks','refusal/revoke',
  'async focus','multitask','mismatch/error/retry','requirements/spaces','islands','privacy','photo','globe',
  'mail','calendar','store','settings','global/scope/identity/keyboard','device identity','narrow/files/agent/edit'];
async function check(p){
  faults=[];const nav=await cdp('Page.navigate',{url:p.url});assert(!nav.errorText,nav.errorText);
  const deadline=Date.now()+65000;let pressed=false;
  while(Date.now()<deadline){
    await sleep(160);if(faults.length)throw Error(faults.join(';'));
    const state=await js(`(()=>{if(location.href!==${JSON.stringify(p.url)}||document.readyState!=='complete')return null;
      const pre=document.querySelector('body > pre');if(pre)return {json:pre.textContent};
      const b=document.querySelector('body > button:last-child');if(b){const {x,y,width,height}=b.getBoundingClientRect();return {x:x+width/2,y:y+height/2}}return null})()`);
    if(!state)continue;
    if(!state.json){if(!pressed){await click(state.x,state.y);pressed=true}continue}
    const result=JSON.parse(state.json);
    const valid=p.suite==='regression' ? result.cases===400&&result.errCount===0&&Array.isArray(result.errors)&&!result.errors.length&&
      JSON.stringify(result.checks)===JSON.stringify(regressionChecks) :
      Array.isArray(result.pass)&&result.pass.length>0&&Array.isArray(result.fail)&&!result.fail.length;
    const ok=!!valid&&!faults.length;console.log(p.name,ok?'PASS':'FAIL',result.cases??result.pass?.length,JSON.stringify(result.fail??result.errors));
    return {name:p.name,ok,result,faults};
  }
  throw Error('No final report: '+p.name);
}
async function freshPage(){
  faults=[];const url=pathToFileURL(html).href;
  const nav=await cdp('Page.navigate',{url});assert(!nav.errorText,nav.errorText);
  for(let i=0;i<60;i++){
    await sleep(50);
    if(await js(`location.href===${JSON.stringify(url)}&&document.readyState==='complete'&&!!document.querySelector('.shortcuts')&&!document.querySelector('.front')`))return;
  }
  throw Error('Clean desktop unavailable');
}
async function capture(name){
  const {data}=await cdp('Page.captureScreenshot',{format:'png'});
  fs.writeFileSync(path.join(run,name+'.png'),Buffer.from(data,'base64'),{flag:'wx'});
}
async function key(key,windowsVirtualKeyCode,modifiers=0,code=key){
  for(const type of ['keyDown','keyUp'])await cdp('Input.dispatchKeyEvent',{type,key,code,windowsVirtualKeyCode,modifiers,text:key==='Enter'&&type==='keyDown'?'\r':undefined});
}
async function point(selector){
  const xy=await js(`(()=>{const e=document.querySelector(${JSON.stringify(selector)});if(!e)return null;
    const r=e.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;
    return r.width>0&&r.height>0&&e.contains(document.elementFromPoint(x,y))?[x,y]:null})()`);
  assert(xy,'Unavailable: '+selector);return xy;
}
async function receipt(input){
  await freshPage();const steps=[];
  if(input==='mouse')await capture('desktop');
  const folder='.shortcuts [data-a="downloads"]',row='.front .exRow[data-name61="Квитанция.pdf"]';
  for(const selector of [folder,row]){
    if(input==='mouse'){
      const xy=await point(selector),count=selector===folder?1:2;
      await click(...xy,count); steps.push({selector,xy,count});
    }else{
      let tabs=0;while(!await js(`document.activeElement.matches(${JSON.stringify(selector)})`)){
        assert(tabs++<100,'Cannot Tab to '+selector);await key('Tab',9);
      }
      await point(selector);await key('Enter',13);steps.push({selector,tabs,key:'Enter'});
    }
    await sleep(160);
  }
  const paper='.front[data-win="pdf"] .paper';
  await capture('receipt-'+input);
  await point(paper+' .sum');await point(paper+' h2 + small');
  const text=await js(`document.querySelector(${JSON.stringify(paper)}).innerText`);
  assert.match(text,/5\s*100\s*₽/);assert.match(text,/Оплатить до 10 января/);
  assert.equal(await js(`document.querySelectorAll('[data-win="pdf"]').length`),1);
  assert.deepEqual(faults,[]);return {steps,total:'5 100 ₽',due:'10 января'};
}
async function main(){
  const version=await cdp('Browser.getVersion');console.log(version.product,file,digest,run);
  const {targetId}=await cdp('Target.createTarget',{url:'about:blank'});
  session=(await cdp('Target.attachToTarget',{targetId,flatten:true})).sessionId;
  for(const domain of ['Page','Runtime','Network'])await cdp(domain+'.enable');
  await cdp('Network.setBlockedURLs',{urls:['http://*','https://*','ws://*','wss://*']});
  await cdp('Emulation.setDeviceMetricsOverride',{width:1280,height:800,deviceScaleFactor:1,mobile:false});
  await cdp('Page.bringToFront');
  const reports=[];
  if(smoke)for(const input of ['mouse','keyboard']){
    const name='receipt-'+input;
    try{const result=await receipt(input);reports.push({name,ok:true,result,faults});console.log(name,'PASS',JSON.stringify(result))}
    catch(e){await capture(name+'-error');console.error(name,String(e));reports.push({name,ok:false,error:String(e),faults})}
  }
  if(smoke&&file.endsWith('-04.html')){
    const journeys=require(checked(path.join(__dirname,'input04.cjs')))({cdp,js,point,key,click,capture,sleep,assert});
    for(const [name,fn] of Object.entries(journeys)){
      try{await freshPage();const result=await fn();assert.deepEqual(faults,[]);reports.push({name,ok:true,result,faults});console.log(name,'PASS',JSON.stringify(result))}
      catch(e){await capture(name+'-error');console.error(name,String(e));reports.push({name,ok:false,error:String(e),faults})}
      finally{await cdp('Emulation.setDeviceMetricsOverride',{width:1280,height:800,deviceScaleFactor:1,mobile:false})}
    }
  }
  for(const page of pages){
    try{reports.push(await check(page))}catch(err){console.error(page.name,String(err));reports.push({name:page.name,ok:false,error:String(err)})}
  }
  assert.equal(sha(fs.readFileSync(html)),digest);
  const scope=full04?'full04':partial?'partial':'control';
  const ok=reports.every(r=>r.ok);
  fs.writeFileSync(path.join(run,'report.json'),JSON.stringify({file,digest,browser:version.product,scope,ok,reports},null,2),{flag:'wx'});
  console.log(scope,ok?'PASS':'FAIL',reports.length);
  if(!reports.every(r=>r.ok))process.exitCode=1;
}
main().catch(e=>{console.error(e,stderr);process.exitCode=1}).finally(async()=>{
  try{if(!ending)await cdp('Browser.close',{},'')}catch(e){if(!ending)console.error(String(e))}
  ending=true;setTimeout(()=>{if(proc.exitCode===null)proc.kill()},3000).unref();
});

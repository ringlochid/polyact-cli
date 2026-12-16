import {chromium} from 'playwright-core'
import fs from 'node:fs'
import assert from 'node:assert/strict'
const remote=process.env.SITE_URL||'https://polyact.ringlochid.me/'
const local=process.env.PREVIEW_URL||'http://localhost:4393/'
const urls=[...fs.readFileSync('dist/sitemap.xml','utf8').matchAll(/<loc>(.+?)<\/loc>/g)].map(m=>m[1])
assert.equal(new Set(urls).size,28)
const browser=await chromium.launch({channel:process.env.CHROME_CHANNEL||'chrome'})
const p=await browser.newPage({permissions:['clipboard-read','clipboard-write']})
p.setDefaultTimeout(4500)
const issues=[],links=new Set(),anchors=new Set()
p.on('pageerror',e=>issues.push(e.message))
p.on('response',r=>{if(r.status()>=400)issues.push(r.url())})
try{
for (const width of [1440,320,390,768]) {
 await p.setViewportSize({width,height:900})
 for (const url of urls){
   assert(url.startsWith(remote))
   const path=url.slice(remote.length)
   if([768,390].includes(width)&&path&&!path.match(/(zh\/$|getting-started|research|demo)/))continue
   await p.goto(local+path)
   await p.evaluate(()=>document.fonts.ready)
   const report=await p.evaluate(()=>{
    document.querySelectorAll('article details').forEach(e=>e.open=true)
    const overflow=document.documentElement.scrollWidth-innerWidth
    const links=[...document.links].map(e=>e.href).filter(h=>h.startsWith(location.origin))
    const ids=[...document.querySelectorAll('[id]')].map(e=>location.pathname+'#'+e.id)
    return {overflow,links,ids,h:document.querySelectorAll('h1').length,canonical:document.querySelector('[rel=canonical]').href,langs:document.querySelectorAll('link[hreflang]').length}
   })
   if(report.overflow||report.h!==1||url!==report.canonical||report.langs!==3)issues.push([width,url,report.overflow,report.h,report.canonical,report.langs])
   report.ids.forEach(a=>anchors.add(a))
   report.links.forEach(a=>links.add(a))
   if(process.env.CAPTURE&&(!path||['demo/','docs/getting-started/','zh/'].includes(path)))await p.screenshot({path:'.preview/'+width+path.replaceAll('/','-')+'.jpg',quality:83,fullPage:!path})
   if(!path||path==='zh/'){
    const color=()=>p.evaluate(()=>getComputedStyle(document.body).backgroundColor)
    const initial=await color()
    await p.click('.theme')
    assert.notEqual(initial,await color())
    if(process.env.CAPTURE&&!path)await p.screenshot({path:'.preview/dark'+width+'.jpg',quality:85})
    await p.click('.theme')
    for (let i=0;i<3;i++){
     await p.locator('.install .choose button').nth(i).click()
     await p.click('.copy')
     assert.equal(await p.evaluate(()=>navigator.clipboard.readText()),await p.textContent('.command code'))
    }
    if(width<830){await p.click('.menu');assert(await p.isVisible('#nav'));await p.keyboard.press('Escape');assert(!await p.isVisible('#nav'))}
    for(let i=0;i<2;i++){
     await p.locator('.replay .choose button').nth(i).click()
     const s=p.locator('.session:visible')
     await s.locator('.track button').first().click()
     assert(await s.locator('.controls button').first().isDisabled())
     const count=await s.locator('.track button').count()
     assert.equal(count,i?5:4)
     for(let n=1;n<count;n++)await s.locator('.controls button').last().click()
     assert(await s.locator('.controls button').last().isDisabled())
     await s.locator('.controls button').first().click()
     assert.equal(await s.locator('.step>div:visible').count(),1)
    }
   }
 }
}
for (const url of links) {
 const {pathname,hash}=new URL(url)
 if(hash&&hash!=='#main'&&!anchors.has(decodeURIComponent(pathname+hash))) issues.push(url)
 if(!fs.existsSync('dist/'+pathname.slice(new URL(local).pathname.length)+(pathname.endsWith('/')?'index.html':'')))issues.push('missing '+url)
}
console.log(links.size,'internal targets',issues)
if(issues.length)process.exitCode=1
}finally{await browser.close()}

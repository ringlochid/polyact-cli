import {chromium} from 'playwright-core'
import assert from 'node:assert/strict'
const browser=await chromium.launch({channel:process.env.CHROME_CHANNEL||'chrome'})
const base=process.env.PREVIEW_URL||'http://localhost:4393/'
try{
 const p=await browser.newPage()
 p.setDefaultTimeout(3000)
 const errors=[]
 p.on('pageerror',e=>errors.push(e.message))
 for (const width of [320,375,1440]){
  await p.setViewportSize({width,height:780})
  for (const lang of ['','zh/']){
   await p.goto(base+lang+'research/')
   await p.evaluate(()=>document.fonts.ready)
   const result=await p.locator('.results').evaluate(t=>[t.clientWidth,t.scrollWidth,t.getBoundingClientRect().right,t.rows[3].innerText])
   console.log(width,lang,result)
   assert(result[2]<=width&&result[1]<=result[0]+1)
   assert.equal(result[3].replace(/\s/g,''),'PolyAct206206')
   if(width===320&&process.env.CAPTURE)await p.locator('.results').screenshot({path:'.preview/table'+lang.slice(0,2)+'.png'})
   if(width!==375) continue
   for (const i of [1,2,0]){
    await p.goto(base+lang)
    await p.locator('.choose button').nth(i).click()
    const cmd=await p.textContent('.command code')
    await p.click('.start')
    if(i){
     assert(await p.evaluate(()=>location.hash&&document.querySelector(':target').nextElementSibling.nextElementSibling.textContent.includes('pa login')))
     await p.locator('article details summary').first().click()
     assert((await p.locator('article details').first().textContent()).includes(cmd))
    }else assert(!new URL(p.url()).hash)
   }
   for(const path of ['','demo/']){
    await p.goto(base+lang+path)
    await p.click('.menu')
    assert(await p.locator('#nav a').first().evaluate(el=>el===document.activeElement))
    await p.keyboard.press('Tab')
    assert(await p.locator('#nav a').nth(1).evaluate(el=>el===document.activeElement))
    await p.keyboard.press('Escape')
    assert(await p.locator('.menu').evaluate(el=>el===document.activeElement))
    await p.locator('.replay .choose button').last().click()
    await p.locator('.session:visible .track button').nth(3).click()
    await p.click('.language')
    await p.waitForSelector('.session:visible .track [aria-current=step]')
    assert.equal(await p.textContent('.session:visible .track [aria-current=step]'),'3:44')
    await p.locator('.session:visible .controls button').last().click()
    await p.click('.language')
    assert.equal(await p.textContent('.session:visible .track [aria-current=step]'),'5:04')
   }
  }
 }
 assert.deepEqual(errors,[])
 console.log('Navigation checks passed')
}finally{await browser.close()}

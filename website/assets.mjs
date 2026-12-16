import fs from 'node:fs'
import path from 'node:path'
const output='public/images'
fs.mkdirSync(output,{recursive:true})
for (const image of ['overview.png','polyact-parallel-en.png','polyact-parallel-zh-CN.png','polyact-wordmark-dark.svg','polyact-wordmark-light.svg']){
 fs.copyFileSync(path.join('../docs/assets',image),path.join(output,image))
}
for(const [pkg,file] of [['@fontsource-variable/inter','inter'],['@fontsource/geist-mono','geist']]){
 fs.copyFileSync('node_modules/'+pkg+'/LICENSE','public/'+file+'-license.txt')
}
const notices=[
 'PolyAct CLI website',
 'Documentation, logo and terminal captures from https://github.com/ringlochid/polyact-cli. Documentation formatted for this website.',
 'Figure 2 from PolyAct: Organising Many Agent Loops Around a Shared Log by Yunan Zhang, https://doi.org/10.5281/zenodo.25140842 (CC BY 4.0, https://creativecommons.org/licenses/by/4.0/).',
 'Replay summaries based on https://ringlochid.me/posts/how-should-agents-share-context/ by Leo.',
 'Fonts: Inter (inter-license.txt) and Geist Mono (geist-license.txt).','',
 ...['NOTICE','LICENSE'].map(file=>fs.readFileSync('../'+file,'utf8'))
]
fs.writeFileSync('public/notices.txt',notices.join('\n').replaceAll('\r\n','\n'))

import MarkdownIt from 'markdown-it'
import anchor from 'markdown-it-anchor'
import fs from 'node:fs'
export const base=import.meta.env.BASE_URL.replace(/\/?$/,'/')
export const repo='https://github.com/ringlochid/polyact-cli'
export const blog='https://ringlochid.me/posts/how-should-agents-share-context/'
export const replay='https://ringlochid.me/polyact-research/polyact_stepper.html'
export const paper='https://doi.org/10.5281/zenodo.25140842'
export const research='https://github.com/ringlochid/polyact-research'
export const dataset='https://huggingface.co/datasets/ringlochid/polyact-run-metrics'
export const space='https://huggingface.co/spaces/ringlochid/polyact'
export const docs=[
['getting-started','Quickstart','快速上手','Install PolyAct CLI on Windows, macOS or Linux, sign in and start working in a repository.','在 Windows、macOS 或 Linux 上安装 PolyAct CLI，完成登录并开始第一次对话。'],
['usage','Working with threads','线程与会话','Follow parallel tasks, interrupt a thread, resume a saved Process or fork a conversation.','查看并行任务、中断线程、恢复会话或从已有记录分叉。'],
['models','Models and providers','模型与服务商','Choose models for the scheduler and worker threads. Connect a Pi provider or local model.','分别为调度器和工作线程选择模型，使用 Pi 接入其他服务商或本地模型。'],
['configuration','Configuration','配置与权限','Set response detail, investigation depth, concurrency and permissions.','调整回答详略、追查深度、并发数和权限。'],
['extensions','Skills and plugins','技能与插件','Add project instructions, skills, plugins and MCP tools to PolyAct CLI.','添加项目指令、技能、插件和 MCP 工具。'],
['interactive','Commands and shortcuts','命令与快捷键','Look up slash commands and keyboard shortcuts for the PolyAct terminal interface.','查阅 PolyAct 终端界面中的斜杠命令和快捷键。'],
['cli','CLI reference','命令行参考','Find PolyAct command-line flags, subcommands and examples for your shell.','查阅 pa 命令行参数、子命令与示例。'],
['automation','Automation','自动化','Run PolyAct in scripts and CI, collect results and resume non-interactive work.','在脚本和 CI 中运行 PolyAct，收集结果并接续任务。'],
['config-keys','Configuration keys','配置键索引','Find top-level and nested PolyAct configuration keys, defaults and feature stages.','查找 PolyAct 配置键、嵌套设置及功能状态。'],
['troubleshooting','Troubleshooting','故障排查','Diagnose startup, authentication, model and configuration issues in PolyAct CLI.','排查启动、登录、模型与配置问题。']
]
export const routes=['','research/','demo/','docs/',...docs.map(([slug])=>'docs/'+slug+'/')]
export function article(slug,lang,url){
 const md=new MarkdownIt({html:true}).use(anchor,{slugify:s=>s.trim().toLowerCase().replace(/[^\p{L}\p{N}\p{M} _-]/gu,'').replace(/ /g,'-')})
 const source=fs.readFileSync('../docs/'+lang+'/'+(slug==='models'?'configuration':slug)+'.md','utf8').replaceAll('\r\n','\n')
 let body=source.slice(source.indexOf('\n# ')).trim()
 if(slug==='models'){
   const part=body.split(/^## /m)[2]
   body='# '+part.replace(/^### /gm,'## ')
 }else if(slug==='configuration'){
   const parts=body.split(/^## /m)
   parts[2]=parts[2].split('\n')[0]+'\n\n'+(lang==='en'?'[Choose a model for the scheduler or threads, set up a provider or use Pi.](models.md)':'[为调度器和工作线程选择模型，配置服务商或使用 Pi。](models.md)')+'\n\n'
   body=parts.join('## ')
 }
 if(slug==='getting-started'){
   const en=lang==='en'
   const scripts=[
    '<details>', '<summary>'+(en?'Linux, macOS and Windows install scripts':'Linux、macOS 和 Windows 安装脚本')+'</summary>', '',
    en?'The scripts install the native CLI only. For Pi models, use the npm package.':'脚本仅安装原生 CLI。使用 Pi 模型请安装 npm 版。','',
    '**Linux / macOS**','','~~~sh','curl -fsSL https://raw.githubusercontent.com/ringlochid/polyact-cli/main/install.sh | sh','~~~','',
    '**Windows · PowerShell**','','~~~powershell','irm https://raw.githubusercontent.com/ringlochid/polyact-cli/main/install.ps1 | iex','~~~','',
    en?'Open a new terminal, then [sign in and start PolyAct](#native-sign-in).':'打开新终端，然后[登录并启动 PolyAct](#原生登录)。','',
    '</details>','', '### npm',''
   ].join('\n')
   body=body.replace(/^(## .+)$/m,(_,title)=>title+'\n\n'+scripts)
 }
 md.renderer.rules.link_open=(tokens,i,o,env,self)=>{
  let token=tokens[i],href=token.attrGet('href')
  if(href.startsWith('configuration.md#')) href=href.replace('configuration.md','models.md')
  if(href.startsWith('../../')) href=repo+'/blob/main/'+href.slice(6)
  else if(href.includes('.md')&&!href.includes('://')){
    const [name,frag]=href.split('#'),key=name.slice(0,-3)
    href=(key==='README'?url+'docs/':docs.some(d=>d[0]===key)?url+'docs/'+key+'/':repo+'/blob/main/docs/'+lang+'/'+name)+(frag?'#'+frag:'')
  }else if(slug==='models'&&href.startsWith('#'))href=url+'docs/configuration/'+href
  token.attrSet('href',href)
  return self.renderToken(tokens,i,o)
 }
 md.renderer.rules.table_open=()=>'<div class="table" tabindex="0"><table>'
 md.renderer.rules.table_close=()=>'</table></div>'
 return md.render(body)
}

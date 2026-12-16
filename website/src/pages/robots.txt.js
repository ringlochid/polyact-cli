import {base} from '../site'
export function GET({site}) {return new Response("User-agent: *\nAllow: /\nSitemap: "+new URL(base+'sitemap.xml',site).href+'\n')}

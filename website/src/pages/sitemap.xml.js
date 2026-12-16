import {routes,base} from '../site'
export function GET({site}) {
return new Response('<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">'+
routes.flatMap(page=>['','zh/'].map(lang=>'<url><loc>'+new URL(base+lang+page,site).href+'</loc></url>')).join('')+'</urlset>')
}

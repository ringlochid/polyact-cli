import { defineConfig } from 'astro/config'
const url = new URL(process.env.SITE_URL || 'https://polyact.ringlochid.me/')
export default defineConfig({site:url.origin,base:url.pathname,trailingSlash:'always',build:{inlineStylesheets:'never'}})

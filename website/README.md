# PolyAct CLI website

The [PolyAct CLI site](https://polyact.ringlochid.me/) includes English and Chinese guides and two short interactive replays from the pi research implementation.

## Development

From the repository root, run `cd website`. Use Node.js 22 and npm. Install dependencies with `npm ci` and run `npm run dev`.

Run `npm run build`, then `npm run preview -- --port 4393`. With the preview running, execute `npm test` in a second terminal with Chrome installed. Set `CHROME_CHANNEL=msedge` for Edge. Run `node check-navigation.mjs` to exercise install links, mobile navigation, the results table and bilingual replay state. The check uses Playwright in a clean browser context.

GitHub Pages deploys only `website/dist/` from main. The custom domain is managed in Pages settings. To serve from another path, set `SITE_URL` to a full URL ending in a slash when building, previewing and testing. Set `PREVIEW_URL` to the local preview URL including the same path prefix.

## Sources

- The site reads [product guides and assets](../docs/) directly at build time. Review embedded HTML before merging documentation changes. The site renders internal links, splits out model selection and uses original screenshots.
- [Research paper](https://doi.org/10.5281/zenodo.25140842) and [replay](https://ringlochid.me/polyact-research/polyact_stepper.html). Figure 2 © Yunan Zhang, licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Summaries refer to selected events from the public runs.
- See [notices](https://polyact.ringlochid.me/notices.txt) for the Apache 2.0 license, upstream credits and separate font licenses.

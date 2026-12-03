# AGENTS.md

This directory is the streamview website: the landing page and the documentation.
It uses Astro and Starlight.

**Before you write or change documentation, read [`../AGENTS.md`](../AGENTS.md).**
It gives the two rules for all documentation text: ASD-STE100 and Diátaxis.

## Where things are

| Path | What it is |
| --- | --- |
| `src/pages/index.astro` | The landing page. |
| `scripts/hero-demo.template.html` | The scripted demo at the top of the landing page. `npm run hero` makes `public/hero-demo.html` from it. |
| `src/content/docs/docs/tutorials/` | Tutorials. |
| `src/content/docs/docs/how-to/` | How-to guides. |
| `src/content/docs/docs/reference/` | Reference. |
| `src/content/docs/docs/explanation/` | Explanation. |
| `src/assets/screens/` | Screenshots of the real page. `npm run screenshots` makes them. |
| `scripts/check-ste.mjs` | The check for the documentation text. |
| `scripts/og.template.html` | The image that a link to the website shows. `npm run og` makes `public/og.png` from it. |
| `src/llms.ts` | The text of `/llms.txt` and `/llms-full.txt`, for AI assistants. The pages come from the documentation. Keep the summary at the top true. |
| `src/components/ReadDiagram.astro` | The diagram at the top of each "Connect to ..." page. Its labels must be true for the current code. |
| `src/site.ts` | The project name and the links that all pages use. |
| `src/example-orders.ts`, `src/pages/examples/orders.jsonl.ts` | The example file of the tutorial "Send JSON records to streamview". The server makes it for each request, so its times are current. It is the one route that is not a static file, and it is why the site has the Vercel adapter. |

## Commands

- `npm run dev`: start the development server.
- `npm run build`: build the site into `dist/`.
- `npm run check:ste`: check the documentation text.
- `npm run hero`: make the hero demo again, with the styles of the real page.
- `npm run og`: make the link image again. Run it after `npm run screenshots` when the look of the page changes.
- `npm run screenshots`: make the screenshots again. Start `streamview demo --port 4750 --no-open` first.

When you start the development server from an agent, use background mode: `astro dev --background`.
Manage it with `astro dev stop`, `astro dev status`, and `astro dev logs`.

## Astro

Full documentation: https://docs.astro.build and https://starlight.astro.build

## The prompt button for AI coding agents

Each how-to guide shows a button below its title: "Copy a prompt for your agent".
The prompt tells the agent to read the Markdown of the page and to do its steps. `src/components/PageTitle.astro` makes it.

- Each page is also available as Markdown, at its address with `.md` at the end. `src/pages/docs/[...slug].md.ts` makes these files.
- Put `agent: false` in the frontmatter of a how-to guide for a task that a person does in the browser, for example to write a note.
- Put `agent: true` in the frontmatter to add the button to a page of a different kind.

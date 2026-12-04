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
| `src/content/guides/` | The guides: one page for one search, for example "visualize Kafka topics". See [The guides](#the-guides). |
| `src/layouts/Guide.astro`, `src/styles/guide.css` | The layout and the styles of a guide. |
| `src/components/SiteHeader.astro`, `src/components/SiteFooter.astro` | The header and the footer of the landing page and of the guides. |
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

## The documentation in the program

`streamview docs` prints the documentation, and a server gives it at `/llms.txt`, `/llms-full.txt`, and `/docs/NAME.md`.
`../server/build.rs` makes that text from the pages in `src/content/docs/docs/` when the program is built.

- The name of a page in the program is the name of its file, for example `connect-to-kafka`. Do not give two pages the same file name.
- The build removes the lines that are only for the website: an `import`, and a component such as `<ReadDiagram kind="kafka" />`. Put each of these on a line of its own.
- A link to `/docs/...` becomes the command that prints that page. A picture becomes its description.
- A note (`:::note` or `:::caution`) becomes a line in bold.
- The prompts for AI agents on the website tell the agent to read `streamview docs` first.

## The prompt button for AI coding agents

Each how-to guide shows a button below its title: "Copy a prompt for your agent".
The prompt tells the agent to read the Markdown of the page and to do its steps. `src/components/PageTitle.astro` makes it.

- Each page is also available as Markdown, at its address with `.md` at the end. `src/pages/docs/[...slug].md.ts` makes these files.
- Put `agent: false` in the frontmatter of a how-to guide for a task that a person does in the browser, for example to write a note.
- Put `agent: true` in the frontmatter to add the button to a page of a different kind.

## The guides

A guide is a page for a person who comes from a search engine or from an AI assistant with one question, for example "visualize Kafka topics".
It is at `/guides/NAME/`. `/guides/` lists all guides.

To add a guide, add one `.mdx` file to `src/content/guides/`. The name of the file is the address.
`src/content.config.ts` gives the fields of the frontmatter. The layout makes these parts from the frontmatter:

- the title, the description, and the image of a link to the page
- the heading, the answer below it, and the first screenshot
- the questions and answers, and the links to the documentation at the end
- the data for search engines (JSON-LD): the article, the path to the page, the steps, and the questions

Rules:

- **Answer first.** The `answer` field is the full answer to the search in two to four sentences, with the command. An AI assistant must be able to quote it alone.
- **Each claim must be true for the current code**, as in the documentation. Say what streamview does not do.
- **Use screenshots of the real page with real data** for the subject of the guide. `node scripts/guide-screenshots.mjs NAME` makes them from a real system. The setup for each guide is at the top of that script. Put them in `src/assets/guides/NAME/`.
- **Write the questions as a person asks them.** Each answer must be complete without the rest of the page.
- **Link to the documentation** for each task, and **link to EventCatalog** where the subject is documentation: streamview shows what happens, and EventCatalog documents what must happen.
- Use short sentences and the words of the documentation. The check `npm run check:ste` does not read the guides.
- Give the part "Get started" two parts. First "Set up with your AI coding agent", with `<GuideAgentPrompt prompt={agentPrompt} />` and a prompt for the subject of the guide. Then "Get started manually", with the steps. Each command in the prompt must be a real command, and the prompt tells the agent to read `streamview docs` first.
- Add the guide to the list in `src/components/SiteFooter.astro`.

# AGENTS.md

Guidance for AI coding agents that work in this repository.

## The project

streamview shows events from Kafka, NATS, RabbitMQ, webhooks, a file, or HTTP on a timeline in the browser.

| Directory | What it contains |
| --- | --- |
| `engine/` | The Rust engine. The build compiles it to WebAssembly. |
| `server/` | The Rust server and the command line. `server/ui/index.html` is the page. |
| `adapters/` | The Node.js programs that read Kafka, NATS, and RabbitMQ. |
| `examples/kafka/`, `examples/nats/`, `examples/rabbitmq/` | Example systems with a real broker, for Docker Compose. |
| `examples/mqtt/` | A small factory on a Mosquitto broker. streamview has no MQTT adapter: the guide "Visualize MQTT topics" pipes `mosquitto_sub` into `streamview serve -`. |
| `examples/vercel/` | `vercel.jq`, the filter that the guide "Visualize Vercel logs" gives: it makes events from `vercel logs --json`. `mock-logs.mjs` prints made-up Vercel logs for the screenshots of that guide. |
| `docs/` | The website: the landing page and the documentation (Astro and Starlight). |
| `browser-demo/` | The live demo, a separate Vercel project. The real page runs in the browser, and the mock order system, the ingest, and the index of the server run in it as WebAssembly. It needs no server. |

- Build: `./build.sh`. Test: `cargo test --workspace`.
- Release: push a tag `vX.Y.Z` that is the same as the version in `server/Cargo.toml`. `.github/workflows/release.yml` does the remainder.
- Always update the changelog page for a release: `docs/src/content/docs/docs/reference/changelog.md`.
  Before you push the tag, move the items below **Not released** to a new section for the version, with the date, above the older versions. Do not release a version that has no section on that page.
  When you change what the program does, add an item below **Not released** in the same commit.
- Users install with `install.sh` or the container image. The documentation mentions Rust and Cargo only on the page "Build streamview from the source code" and where it explains the design.
- Website: `cd docs`, then `npm run dev` or `npm run build`.
- Live demo: `browser-demo/build.sh` makes `browser-demo/site/`. Vercel runs it for each push. `browser-demo/web/demo.js` answers the requests of the page, and `Demo::answer` in `browser-demo/src/lib.rs` gives the same answers as the server.
  When the page sends a new request to `/api/...`, add the answer to `Demo::answer`. A test fails until you do.
- Check the documentation text: `cd docs`, then `npm run check:ste`.

## Writing documentation

Two rules apply to all text in `docs/src/content/docs/` and to `README.md`:

1. Write in ASD-STE100 (Simplified Technical English).
2. Give each page one of the four Diátaxis kinds (https://diataxis.fr/).

When a change to the program changes what a page says, change the page in the same commit.
When you change a part of a page, write that part in STE. Do not write a full page again if the task did not ask for it.

### ASD-STE100

Readers come to the documentation to do a task. STE removes the two primary causes of incorrect reading:
a word that has more than one meaning, and a sentence that has more than one structure.
Apply the rules while you write. Do not write a dense draft and correct it later.

The rules apply to page text, headings, list items, tables, asides, image alt text, and the frontmatter `title` and `description`.

| Rule | Do | Do not |
| --- | --- | --- |
| One idea in each sentence | "Run the command. Then open the page." | "Run the command and then open the page, which shows the events." |
| Sentence length | 20 words or fewer for a step, 25 or fewer for a description | Long chains of clauses |
| Active voice | "streamview deletes the old events." | "The old events are deleted." |
| Simple tenses | "The command starts the server." | "The command will have started the server." |
| One word for one meaning | Select one term and use it each time | "channel", "stream" and "topic" for the same thing |
| One part of speech for each word | "Add a filter." | "Filter the events down." |
| No missing words | Keep the subject, the verb and the article | "Events not stored are lost" |
| Literal words | "The memory becomes larger with time." | Idioms and metaphors: "memory balloons", "under the hood" |
| No contractions | "do not", "cannot", "it is" | "don't", "can't", "it's" |
| Instructions | Start with a verb: "Click **Live**." | "You will want to click Live." |
| Lists | A numbered list for 3 or more steps, a bulleted list for 3 or more items | A sequence in one sentence |
| Paragraphs | One topic, 6 sentences or fewer | Paragraphs that have many topics |
| Hedges | One hedge at most: "The broker is possibly not ready." | "This may possibly cause a problem that could…" |
| Technical names | Keep the technical name that you need, and define it one time | Internal names that the reader did not see before |
| Punctuation and spelling | American spelling, the Oxford comma | The em-dash |

### Terms in this repository

Use these words each time, so that one idea always has one name:

- **event**: one message, in the CloudEvents JSON format. Use "message" only for the data in a broker before streamview reads it.
- **channel**: all events that have the same `type` and come from the same topic, subject, or queue. Not "stream" and not "feed".
- **lane**: the row on the timeline that shows one channel.
- **set**: a group of channels that the user gives a name.
- **flagged event**: an event that is different from the usual events of its channel.
- **order**: a group of events that have the same correlation ID. The panel shows them as the **trace**.
- **note**: a text that a user puts at one time on the timeline.
- **page**: what the browser shows. **server**: the `streamview` program while it runs.
- **documentation**, not "docs", in sentences. Keep `docs` in paths and URLs.
- **for example**, not "e.g.".
- **person** and **persons**, not "people", for the users of a shared server.
- Write `streamview` in lowercase, also at the start of a sentence.

### Leave these as they are

- Code, commands, file names, paths, options and API names.
- Product names (Kafka, NATS, JetStream, RabbitMQ, CloudEvents, Docker) and the labels of the page. Write a label in bold, as the page shows it: **Copy link**.
- Quoted text. Quote a log or an error message exactly.

Precision is more important than length. If a shorter sentence loses a condition, a number or a warning, keep the longer sentence.

### Diátaxis

Each page is one of four kinds. The kind decides the directory and how you write the page.
Do not mix kinds on one page. If a how-to guide needs an explanation, write a link to an explanation page.

| Kind | Directory | The reader | The page |
| --- | --- | --- | --- |
| Tutorial | `docs/src/content/docs/docs/tutorials/` | Is new, and wants to learn | A lesson. The reader does each step and always sees a result. |
| How-to guide | `docs/src/content/docs/docs/how-to/` | Knows the tool, and has a task | The steps for one task. Nothing else. |
| Reference | `docs/src/content/docs/docs/reference/` | Works, and needs a fact | A complete and exact description. Tables and lists. No steps, no opinions. |
| Explanation | `docs/src/content/docs/docs/explanation/` | Wants to understand | The reasons, the design and the limits. No steps. |

**Tutorial**

- Give the title the result: "See your first events".
- Tell the reader at the start what they will make and what they need.
- Give one path. Do not give alternatives or options.
- After each step, tell the reader what they see.
- Use only commands that we ran and that work. The reader must not fail.
- Explain only what the step needs. Give a link for the remainder.

**How-to guide**

- Give the title the task: "Connect to a Kafka cluster".
- Start with what the reader needs. Then give numbered steps.
- Assume that the reader knows the basic ideas. Do not teach.
- Give the conditions and the alternatives that a real task has.
- End when the task is done. Give links to the related reference pages.

**Reference**

- Give the title the name of the thing: "Command line".
- Use the structure of the thing that the page describes: one section for each command, one row for each option.
- Give each option its default value and its unit.
- Describe. Do not instruct and do not explain why.
- Keep the page complete. When you add an option to the program, add it to the page.

**Explanation**

- Give the title the topic: "How streamview reads without taking messages".
- Give the reasons, the alternatives that we did not use, and the limits.
- Use sentences and paragraphs. Do not give steps.
- A link to a how-to guide tells the reader where to do the work.

### Check before you finish

- Run `npm run check:ste` in `docs/`. It finds long sentences, contractions, the em-dash and words that we do not use.
- Does a sentence give two instructions?
- Does the same thing have two different names on the page?
- Can a passive sentence name the person or the tool that does the action?
- Is the page only one Diátaxis kind?
- Did you run each command on the page?

## The landing page

`docs/src/pages/index.astro` is the landing page. It follows the design of the EventCatalog website:
one column of 1280px with thin lines, real product screens, little motion.

- The website is dark by default, as streamview itself. A button in the header changes it to light.
  Each color on the landing page is a variable in `docs/src/styles/landing.css`, with a value for each theme.
  When you add a color, add both values. Look at the page in the two themes.
- The landing page and the documentation keep the selected theme under one key, `starlight-theme`.

- Show the product for each claim. Use a real screenshot or the scripted demo, not an illustration.
- Make screenshots with `npm run screenshots` in `docs/`. The script starts from a running `streamview demo`.
- Do not claim what the program does not do. Each claim on the landing page must be true for the current code.
- The text on the landing page is short and literal. Follow the STE rules there too, but a headline can be a fragment.
- The hero demo (`docs/public/hero-demo.html`) is a scripted copy of the page. Do not edit that file.
  Edit `docs/scripts/hero-demo.template.html`. Then run `npm run hero` in `docs/`.
  The command copies the styles and the broker icons from `server/ui/index.html`. Run it when the real page changes its look.

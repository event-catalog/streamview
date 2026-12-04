// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import vercel from '@astrojs/vercel';

// The same addresses are in src/site.ts.
const origin = 'https://www.eventcatalog.dev';
const base = '/tools/streamview';
const github = 'https://github.com/event-catalog/streamview';

// https://astro.build/config
export default defineConfig({
	// The website is a part of eventcatalog.dev, which sends each address below `base` to this project.
	// That site has no `/` at the end of an address, so this one has none also.
	site: origin,
	base,
	trailingSlash: 'never',
	// All pages are static files. The adapter is for /examples/orders.jsonl only, which the
	// server makes for each request.
	adapter: vercel(),
	devToolbar: { enabled: false },
	integrations: [
		starlight({
			title: 'streamview',
			description: 'streamview shows the events of your system on a live timeline in the browser: Kafka, NATS, RabbitMQ, webhooks, and each command that prints JSON.',
			logo: { src: './src/assets/mark.svg', alt: '' },
			favicon: '/favicon.svg',
			// The image that a link to a documentation page shows. `npm run og` makes it.
			head: [
				{ tag: 'meta', attrs: { property: 'og:image', content: origin + base + '/og.png' } },
				{ tag: 'meta', attrs: { property: 'og:image:width', content: '1200' } },
				{ tag: 'meta', attrs: { property: 'og:image:height', content: '630' } },
				{ tag: 'meta', attrs: { property: 'og:image:alt', content: 'The streamview page: one lane for each channel, with events on a timeline.' } },
				{ tag: 'meta', attrs: { name: 'twitter:image', content: origin + base + '/og.png' } },
				{ tag: 'link', attrs: { rel: 'alternate', type: 'text/plain', href: '/llms.txt', title: 'A summary of streamview for AI assistants' } },
			],
			social: [{ icon: 'github', label: 'GitHub', href: github }],
			customCss: ['./src/styles/docs.css'],
			components: {
				SiteTitle: './src/components/DocsSiteTitle.astro',
				// The title, and the button that copies a prompt for an AI coding agent.
				PageTitle: './src/components/PageTitle.astro',
				// A link to the live demo, before the GitHub icon.
				SocialIcons: './src/components/SocialIcons.astro',
				// Dark is the default theme, with one button for light.
				ThemeProvider: './src/components/ThemeProvider.astro',
				ThemeSelect: './src/components/ThemeSelect.astro',
			},
			lastUpdated: false,
			pagination: true,
			// The four Diátaxis kinds. A new page shows automatically in the group of its directory.
			sidebar: [
				{ label: 'Start here', items: [{ label: 'What streamview is', slug: 'docs' }] },
				{ label: 'Tutorials', items: [{ autogenerate: { directory: 'docs/tutorials' } }] },
				{ label: 'How-to guides', items: [{ autogenerate: { directory: 'docs/how-to' } }] },
				{ label: 'Reference', items: [{ autogenerate: { directory: 'docs/reference' } }] },
				{ label: 'Explanation', items: [{ autogenerate: { directory: 'docs/explanation' } }] },
				// The documentation as plain text, for AI assistants. src/llms.ts makes the two files.
				{ label: 'For AI agents', items: [
					{ label: 'llms.txt', link: '/llms.txt', attrs: { target: '_blank' } },
					{ label: 'llms-full.txt', link: '/llms-full.txt', attrs: { target: '_blank' } },
				] },
			],
		}),
	],
});

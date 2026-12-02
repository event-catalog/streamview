// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// The repository is not public yet. Change this address when it is (also in src/site.ts).
const github = 'https://github.com/event-catalog/streamview';

// https://astro.build/config
export default defineConfig({
	devToolbar: { enabled: false },
	integrations: [
		starlight({
			title: 'streamview',
			description: 'streamview shows the events of your Kafka topics and NATS subjects on a live timeline in the browser.',
			logo: { src: './src/assets/mark.svg', alt: '' },
			favicon: '/favicon.svg',
			social: [{ icon: 'github', label: 'GitHub', href: github }],
			customCss: ['./src/styles/docs.css'],
			components: {
				SiteTitle: './src/components/DocsSiteTitle.astro',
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
			],
		}),
	],
});

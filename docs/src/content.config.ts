import { defineCollection, z } from 'astro:content';
import { docsLoader } from '@astrojs/starlight/loaders';
import { docsSchema } from '@astrojs/starlight/schema';
import { glob } from 'astro/loaders';

export const collections = {
	docs: defineCollection({ loader: docsLoader(), // `agent` adds or removes the button that copies a prompt for an AI coding agent. See src/components/PageTitle.astro.
		schema: docsSchema({ extend: z.object({ agent: z.boolean().optional() }) }) }),
	// The guides: one page for one search, for example "visualize Kafka topics". See AGENTS.md.
	guides: defineCollection({
		loader: glob({ pattern: '*.mdx', base: './src/content/guides' }),
		schema: ({ image }) => z.object({
			// The text of the browser tab and of a search result. Put the search words first.
			title: z.string().max(65),
			description: z.string().max(165),
			// The heading of the page.
			heading: z.string(),
			// The answer to the search, in two to four sentences. It is the first text of the page.
			answer: z.string(),
			// The words of the search, for the list of guides.
			topic: z.string(),
			published: z.coerce.date(),
			updated: z.coerce.date(),
			hero: image(),
			heroAlt: z.string(),
			heroCaption: z.string(),
			// The image that a link to the guide shows, 1200 by 630. `node scripts/og-guide.mjs NAME` makes it.
			// Without it, a link shows the hero.
			og: image().optional(),
			// The mark of the subject, at the right of the head of the guide. See src/components/GuideMarks.astro.
			mark: z.enum(['kafka', 'nats', 'mqtt', 'vercel']),
			// The address bar of the window around a screenshot.
			address: z.string().default('localhost:4747'),
			// The steps to start. They are on the page, and in the data for search engines.
			steps: z.array(z.object({ name: z.string(), text: z.string(), code: z.string().optional() })),
			// Questions and answers. They are on the page, and in the data for search engines.
			faq: z.array(z.object({ question: z.string(), answer: z.string() })),
			// The documentation pages for the next step.
			docs: z.array(z.object({ label: z.string(), text: z.string(), href: z.string() })),
		}),
	}),
};

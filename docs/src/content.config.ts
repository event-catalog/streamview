import { defineCollection, z } from 'astro:content';
import { docsLoader } from '@astrojs/starlight/loaders';
import { docsSchema } from '@astrojs/starlight/schema';

export const collections = {
	docs: defineCollection({ loader: docsLoader(), // `agent` adds or removes the button that copies a prompt for an AI coding agent. See src/components/PageTitle.astro.
		schema: docsSchema({ extend: z.object({ agent: z.boolean().optional() }) }) }),
};

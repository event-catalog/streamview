// Each documentation page as Markdown, at the address of the page with `.md` at the end.
// The prompt that a page copies for an AI coding agent sends the agent to this file.
import type { APIRoute, GetStaticPaths } from 'astro';
import { getCollection } from 'astro:content';
import { SITE } from '../../site';

export const getStaticPaths: GetStaticPaths = async () =>
  (await getCollection('docs'))
    .filter((entry) => !entry.data.draft && entry.id.startsWith('docs/'))
    .map((entry) => ({ params: { slug: entry.id.slice('docs/'.length) }, props: { entry } }));

export const GET: APIRoute = ({ props }) => {
  const { entry } = props;
  // Remove the lines that are only for the website: imports and components.
  const body = (entry.body ?? '').replace(/^import .*$|^<[A-Z].*\/>$/gm, '').replace(/\n{3,}/g, '\n\n').trim();
  // Make the links to other pages full addresses, so that they work from a file.
  const linked = body.replace(/\]\(\/(?!\/)([^)#]*?)\/?([)#])/g, (_, path, end) => `](${SITE.url}/${path}${end}`);
  const text = [`# ${entry.data.title}`, '', entry.data.description ?? '', '', `Source: ${SITE.url}/${entry.id}`, '', linked, ''].join('\n');
  return new Response(text, { headers: { 'Content-Type': 'text/markdown; charset=utf-8' } });
};

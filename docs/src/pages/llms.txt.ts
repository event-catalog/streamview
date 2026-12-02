// /llms.txt: a short summary of streamview and a list of all documentation pages, for AI assistants.
import type { APIRoute } from 'astro';
import { SITE } from '../site';
import { SUMMARY, pages } from '../llms';

export const GET: APIRoute = async () => {
  const parts = [SUMMARY, '', `The full text of all pages is in one file: ${SITE.url}/llms-full.txt`];
  for (const kind of await pages()) {
    parts.push('', `## ${kind.title}`, '', kind.about, '');
    for (const page of kind.entries) parts.push(`- [${page.title}](${page.url}): ${page.description}`);
  }
  return new Response(parts.join('\n') + '\n', { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
};

// /llms-full.txt: the full text of all documentation pages in one file, for AI assistants.
import type { APIRoute } from 'astro';
import { SUMMARY, pages } from '../llms';

export const GET: APIRoute = async () => {
  const parts = [SUMMARY];
  for (const kind of await pages()) {
    for (const page of kind.entries) parts.push('', '---', '', `# ${page.title}`, '', `Kind: ${kind.title}. Address: ${page.url}`, '', page.description, '', page.body);
  }
  return new Response(parts.join('\n') + '\n', { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
};

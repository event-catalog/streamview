// The website is below SITE.base on eventcatalog.dev, but the pages and the Markdown files write
// their links from the root of this website, for example `/docs/reference/limits/`. This makes each
// such link in a page a link below SITE.base, with no `/` at its end. The source stays easy to read,
// and the documentation in the program (server/build.rs) reads the same source.
import { defineMiddleware } from 'astro:middleware';
import { SITE } from './site';

/** A link from the root of this website, as a link below SITE.base. */
export function below(link: string): string {
  if (!link.startsWith('/') || link.startsWith('//')) return link;
  const at = link.search(/[?#]/);
  let path = at < 0 ? link : link.slice(0, at);
  const rest = at < 0 ? '' : link.slice(at);
  if (path !== SITE.base && !path.startsWith(SITE.base + '/')) path = SITE.base + path;
  return path.replace(/\/+$/, '') + rest;
}

const TAG = /<[a-zA-Z][^<>]*>/g;
const LINK = /(\s(?:href|src|poster|action)=)(["'])(\/[^"']*)\2/g;

export const onRequest = defineMiddleware(async (_context, next) => {
  const response = await next();
  if (!(response.headers.get('content-type') ?? '').includes('text/html')) return response;
  const page = (await response.text()).replace(TAG, (tag) =>
    tag.replace(LINK, (_all, name, quote, link) => name + quote + below(link) + quote));
  const headers = new Headers(response.headers);
  headers.delete('content-length');
  return new Response(page, { status: response.status, statusText: response.statusText, headers });
});

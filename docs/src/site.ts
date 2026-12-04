// The names and links that all pages use. Change them here only.
export const SITE = {
  name: 'streamview',
  tagline: 'See every event as it happens.',
  // The website is a part of eventcatalog.dev. That site sends each address below `base` to this one,
  // and it has no `/` at the end of an address. astro.config.mjs has the same two values.
  origin: 'https://www.eventcatalog.dev',
  base: '/tools/streamview',
  url: 'https://www.eventcatalog.dev/tools/streamview',
  github: 'https://github.com/event-catalog/streamview',
  // The live demo: the real page, with made-up events, in the browser. A separate Vercel project: see browser-demo/.
  demo: 'https://streamview-demo.eventcatalog.dev',
  eventcatalog: 'https://www.eventcatalog.dev',
  docs: '/docs',
  install: 'curl -fsSL https://github.com/event-catalog/streamview/releases/latest/download/install.sh | sh',
  image: 'ghcr.io/event-catalog/streamview',
};

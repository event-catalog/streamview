// /examples/orders.jsonl: the example file of the tutorial "Send JSON records to streamview".
// The server makes it for each request, so that its last record is from this moment.
import type { APIRoute } from 'astro';
import { exampleOrders } from '../../example-orders';

export const prerender = false;

export const GET: APIRoute = ({ url }) => {
  const asked = Number(url.searchParams.get('minutes'));
  const minutes = Number.isFinite(asked) && asked > 0 ? Math.min(60, asked) : 15;
  return new Response(exampleOrders(Date.now(), minutes), {
    headers: { 'Content-Type': 'application/x-ndjson; charset=utf-8', 'Cache-Control': 'no-store' },
  });
};

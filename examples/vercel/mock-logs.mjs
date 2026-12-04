// Prints made-up `vercel logs --json` lines for a small Next.js shop: requests, function invocations,
// and runtime logs, in the shape that the Vercel CLI prints. The guide "Visualize Vercel logs" uses it
// for its screenshots.
//
//   node mock-logs.mjs | jq -c -f vercel.jq | streamview serve - --sort
//
// The shop runs for 12 minutes, until now. It has two faults:
// - 7 minutes ago, the payment provider stops for 90 seconds. /api/checkout times out and returns 500.
//   When it comes back, it sends its webhooks again, together.
// - 3 minutes ago, a new deployment starts. The first invocations of each function are cold starts.

const now = Date.now();
const start = now - 12 * 60_000;
const outage = { from: now - 7 * 60_000, to: now - 7 * 60_000 + 90_000 };
const deployAt = now - 3 * 60_000;
const projectId = 'prj_8hQe2LwZcV7nR4tYb1KxMfJs9uDa';
const deployments = ['dpl_5Ytq9WcKr2hLxP7nBv3JdM6sFgEa', 'dpl_GzR4mN8kTq1VbX6cHs2LpW9yUe3D'];
const hostname = 'shop.acme-store.com';
const regions = ['iad1', 'iad1', 'iad1', 'fra1', 'lhr1', 'sfo1', 'gru1', 'hnd1'];
const countries = ['US', 'US', 'US', 'GB', 'DE', 'FR', 'NL', 'CA', 'BR', 'IN', 'AU', 'JP'];
const agents = [
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36',
  'Mozilla/5.0 (iPhone; CPU iPhone OS 19_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.1 Mobile/15E148 Safari/604.1',
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36 Edg/158.0.0.0',
  'Mozilla/5.0 (X11; Linux x86_64; rv:161.0) Gecko/20100101 Firefox/161.0',
];
const products = ['trail-runner-2', 'merino-hoodie', 'canvas-tote', 'wool-beanie', 'rain-shell', 'city-backpack'];

let seed = 7;
const random = () => { seed = (seed * 16807) % 2147483647; return (seed - 1) / 2147483646; };
const pick = (list) => list[Math.floor(random() * list.length)];
const between = (low, high) => Math.round(low + random() * (high - low));
const chars = (alphabet, length) => Array.from({ length }, () => pick(alphabet)).join('');
const hex = (length) => chars('0123456789abcdef', length);
const ulid = () => chars('0123456789ABCDEFGHJKMNPQRSTVWXYZ', 26);
const iso = (ms) => new Date(ms).toISOString();

const lines = [];
const out = (type, data) => lines.push(JSON.stringify({ type, data }));
const coldDone = new Set();

function request(at, route, path, method, options = {}) {
  const deploymentId = at < deployAt ? deployments[0] : deployments[1];
  const requestId = `${chars('abcdefghijklmnopqrstuvwxyz0123456789', 5)}-${Math.round(at)}-${hex(12)}`;
  const region = pick(regions);
  const agent = options.agent ?? pick(agents);
  const status = options.status ?? 200;
  const isFunction = options.function !== false;
  const common = { projectId, requestId, deploymentId, environment: 'production', requestHostname: hostname, requestPath: path, requestMethod: method };
  out('request', {
    timestamp: iso(at), ...common, httpStatus: status, route, pathType: isFunction ? 'func' : 'static',
    cacheResult: isFunction ? 'MISS' : pick(['HIT', 'HIT', 'HIT', 'STALE']), edgeNetworkRegion: region, service: route,
    clientIpCountry: options.country ?? pick(countries), clientUserAgent: agent, wafAction: 'allow',
  });
  if (!isFunction) return;
  const key = deploymentId + route;
  const cold = !coldDone.has(key) || random() < 0.03;
  coldDone.add(key);
  const duration = options.duration ?? between(40, 180);
  out('invocation', {
    timestamp: iso(at + 2), ...common, invocationId: ulid(), httpStatus: status, route, pathType: 'func', runtime: 'nodejs24.x',
    functionRegion: 'iad1', functionStartType: cold ? 'cold' : 'hot', edgeNetworkRegion: region, errorCode: status >= 500 ? 'FUNCTION_INVOCATION_FAILED' : '',
    clientUserAgent: agent, workflowRunId: '', workflowStepId: '', functionDurationMs: duration, ttfbMs: String(duration + between(4, 20)),
    billedDurationMs: String(duration), functionCpuTimeMs: Math.round(duration * 0.4), peakMemoryMb: between(140, 260), provisionedMemoryMb: 2048,
    coldStartDurationMs: cold ? between(280, 620) : -1,
  });
  let offset = 3;
  for (const [level, message] of options.logs ?? []) {
    offset += between(5, Math.max(6, Math.round(duration / 3)));
    out('log', {
      timestamp: iso(at + offset), projectId, level, source: 'function', environment: 'production', deploymentId, requestId,
      domain: hostname, requestPath: path, requestMethod: method, region: 'iad1', service: route, traceId: hex(32), spanId: hex(16),
      runtime: 'nodejs24.x', stream: level === 'error' ? 'stderr' : 'stdout', message,
    });
  }
}

const down = (at) => at >= outage.from && at < outage.to;
for (let at = start; at < now; at += between(250, 900)) {
  const roll = random();
  if (roll < 0.20) request(at, '/', '/', 'GET', { function: false });
  else if (roll < 0.30) request(at, '/favicon.ico', '/favicon.ico', 'GET', { function: false });
  else if (roll < 0.55) { const slug = pick(products); request(at, '/products/[slug]', `/products/${slug}`, 'GET'); }
  else if (roll < 0.57) request(at, '/products/[slug]', `/products/${pick(['summer-sale', 'gift-card-old', 'undefined'])}`, 'GET', { status: 404, duration: between(20, 60) });
  else if (roll < 0.75) request(at, '/api/cart', '/api/cart', pick(['GET', 'POST', 'POST']), { duration: between(30, 90) });
  else if (roll < 0.86) {
    const cart = `crt_${hex(10)}`;
    if (down(at)) {
      // The shopper tries again, one to three times.
      for (let attempt = 0, tries = between(1, 3); attempt < tries; attempt++) {
        request(at + attempt * between(12_000, 16_000), '/api/checkout', '/api/checkout', 'POST', {
          status: 500, duration: between(9950, 10050),
          logs: [['info', `checkout.started cart=${cart}`], ['error', 'Error: payment provider request timed out after 10000ms (POST /v1/payment_intents)']],
        });
      }
    } else {
      const slow = at >= outage.to && at < outage.to + 60_000;
      request(at, '/api/checkout', '/api/checkout', 'POST', {
        duration: slow ? between(900, 2400) : between(180, 420),
        logs: [
          ['info', `checkout.started cart=${cart}`],
          ['info', `payment_intent.created pi_${hex(14)}`],
          ...(slow ? [['warning', `payment provider slow: ${between(800, 2200)}ms`]] : []),
          ['info', `order.created ord_${hex(8)}`],
        ],
      });
    }
  } else if (!down(at)) {
    request(at, '/api/webhooks', '/api/webhooks', 'POST', {
      agent: 'PaymentsWebhooks/1.0', country: 'US', duration: between(25, 70),
      logs: [['info', `webhook payment_intent.succeeded evt_${hex(12)}`]],
    });
  }
}
// When the provider comes back, it sends the webhooks of the outage again, together.
for (let i = 0; i < 46; i++) {
  request(outage.to + 4000 + i * between(80, 260), '/api/webhooks', '/api/webhooks', 'POST', {
    agent: 'PaymentsWebhooks/1.0', country: 'US', duration: between(30, 110),
    logs: [['info', `webhook payment_intent.succeeded evt_${hex(12)}`]],
  });
}

// The Vercel CLI prints the newest record first, and a summary line at the end.
lines.reverse();
for (const line of lines) console.log(line);
console.log(JSON.stringify({ type: 'summary', recordsReturned: lines.length, timeRange: { start: iso(start), end: iso(now) }, pagination: { hasMore: false, next: null }, excludedIntervals: [] }));

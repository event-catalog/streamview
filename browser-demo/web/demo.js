// The live demo of the website, without a server.
//
// The page is the same page that the server gives. This script loads before it, and sends
// the page's requests to /api/... to demo.wasm: the mock order system, the ingest and the
// index of the server, compiled to WASM (see browser-demo/src/lib.rs). The answers are the
// same as the answers of `streamview demo --public`. All other requests, such as
// engine.wasm and the fonts, go to the network as usual.
(() => {
  const RATE = 5;               // orders per second, the same as `streamview demo`
  const BACKFILL = 15 * 60;     // seconds of the recent past to show at once
  const KEEP = 30 * 60;         // seconds of events to keep; older events are dropped
  const TICK_MS = 250;

  const network = window.fetch.bind(window);
  let waiting = [];             // streams that wait for the next tick

  const ready = WebAssembly.instantiateStreaming(network('/demo.wasm'), {
    env: { now_ms: () => Date.now(), monotonic_ms: () => performance.now() },
  }).then(({ instance }) => {
    const wasm = instance.exports;
    wasm.demo_start(RATE, BACKFILL, KEEP);
    wasm.demo_tick();
    setInterval(() => {
      wasm.demo_tick();
      const wake = waiting;
      waiting = [];
      wake.forEach((resolve) => resolve());
    }, TICK_MS);
    return wasm;
  });

  // As GET /api/stream on the server: all frames, then new frames while they arrive. When old
  // events are dropped, the stream ends, and the page asks again from the start.
  function stream(wasm) {
    const epoch = wasm.demo_epoch();
    let sent = 0;
    return new ReadableStream({
      async pull(controller) {
        for (;;) {
          if (wasm.demo_epoch() !== epoch) { controller.close(); return; }
          const length = wasm.demo_log_len();
          if (length > sent) {
            const end = Math.min(length, sent + (1 << 20));
            // Copy the bytes: the WASM memory can move when it becomes larger.
            controller.enqueue(new Uint8Array(wasm.memory.buffer, wasm.demo_log_ptr() + sent, end - sent).slice());
            sent = end;
            return;
          }
          await new Promise((resolve) => waiting.push(resolve));
        }
      },
    });
  }

  // Every other request: demo.wasm answers it. See `demo_request` in lib.rs for the format.
  async function answer(wasm, method, url, init) {
    const body = init && init.body ? new TextEncoder().encode(String(init.body)) : new Uint8Array();
    const head = new TextEncoder().encode(method + ' ' + url.pathname + url.search + '\n');
    const input = new Uint8Array(wasm.memory.buffer, wasm.demo_input(head.length + body.length), head.length + body.length);
    input.set(head);
    input.set(body, head.length);
    const length = wasm.demo_request();
    const text = new Uint8Array(wasm.memory.buffer, wasm.demo_text_ptr(), length).slice();
    const end = text.indexOf(10);
    const [status, type, events] = new TextDecoder().decode(text.subarray(0, end)).split(' ');
    const headers = { 'Content-Type': type };
    if (events !== '-') headers['X-Streamview-Events'] = events;
    return new Response(status === '204' ? null : text.subarray(end + 1), { status: Number(status), headers });
  }

  window.fetch = (input, init) => {
    const url = new URL(input instanceof Request ? input.url : String(input), location.href);
    if (url.origin !== location.origin || !url.pathname.startsWith('/api/')) return network(input, init);
    const method = ((init && init.method) || (input instanceof Request ? input.method : 'GET')).toUpperCase();
    return ready.then((wasm) => (method === 'GET' && url.pathname === '/api/stream'
      ? new Response(stream(wasm), { headers: { 'Content-Type': 'application/octet-stream' } })
      : answer(wasm, method, url, init)));
  };
})();

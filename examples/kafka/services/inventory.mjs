// Reserves stock for each order.
import { between, cloudEvent, connectProducer, consume, ensureTopics, log, pick, sleep } from './lib.mjs';

await ensureTopics(['orders.placed', 'inventory.reserved', 'inventory.rejected']);
const publish = await connectProducer();

await consume('inventory', ['orders.placed'], async (event) => {
  const { orderId, items } = event.data;
  await sleep(between(20, 120)); // looking up stock
  const context = { orderId, traceparent: event.traceparent };
  if (Math.random() < 0.02) {
    await publish('inventory.rejected', cloudEvent('inventory.rejected', { orderId, reason: 'out_of_stock' }, context), orderId);
  } else {
    await publish('inventory.reserved', cloudEvent('inventory.reserved', { orderId, warehouse: pick(['LHR-1', 'MAN-2', 'EDI-1']), lines: items }, context), orderId);
  }
});
log('consuming orders.placed');

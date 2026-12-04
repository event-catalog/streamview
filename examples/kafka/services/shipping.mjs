// Ships an order once it is both paid for and reserved. Those arrive on different topics,
// in either order, so this service remembers what it has seen for each order.
import { between, cloudEvent, connectProducer, consume, ensureTopics, log, pick } from './lib.mjs';

await ensureTopics(['payments.captured', 'inventory.reserved', 'shipments.created']);
const publish = await connectProducer();
const waiting = new Map(); // orderId -> { paid, reserved, traceparent, since }
let shipmentSequence = Date.now() % 100_000_000;

await consume('shipping', ['payments.captured', 'inventory.reserved'], async (event, topic) => {
  const { orderId } = event.data;
  const order = waiting.get(orderId) || { since: Date.now() };
  if (topic === 'payments.captured') order.paid = true; else order.reserved = true;
  order.traceparent = event.traceparent;
  waiting.set(orderId, order);
  if (!order.paid || !order.reserved) return;

  waiting.delete(orderId);
  setTimeout(() => {
    const data = { orderId, shipmentId: 'shp_' + (shipmentSequence++).toString(36), carrier: pick(['royal-mail', 'dpd', 'evri']) };
    publish('shipments.created', cloudEvent('shipments.created', data, { orderId, traceparent: order.traceparent }), orderId).catch((error) => log('shipment failed', error.message));
  }, between(1000, 4000)); // picking and packing
});
log('consuming payments.captured and inventory.reserved');

// Orders that never complete (a failed payment, no stock) are forgotten after ten minutes.
setInterval(() => {
  const cutoff = Date.now() - 600_000;
  for (const [orderId, order] of waiting) if (order.since < cutoff) waiting.delete(orderId);
}, 60_000);

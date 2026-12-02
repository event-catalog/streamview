// Tells the customer what happened. This is the old service nobody has migrated: it
// writes plain JSON, not CloudEvents, so whatever reads it has to work out what it is.
import { connectProducer, consume, ensureTopics, log, pick } from './lib.mjs';

await ensureTopics(['shipments.created', 'payments.failed', 'notifications.sent']);
const publish = await connectProducer();

await consume('notifications', ['shipments.created', 'payments.failed'], async (event, topic) => {
  if (topic === 'payments.failed' && event.data.willRetry) return; // nothing to tell the customer yet
  const { orderId } = event.data;
  await publish('notifications.sent', {
    orderId,
    medium: pick(['email', 'email', 'sms', 'push']),
    template: topic === 'shipments.created' ? 'order-shipped' : 'payment-failed',
    sentAt: Date.now(),
  }, orderId);
});
log('consuming shipments.created and payments.failed');

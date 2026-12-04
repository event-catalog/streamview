#!/bin/sh
# A small factory on MQTT: two lines with sensors, a press, and batches that go through three steps.
# Faults come round on the clock: line 2's temperature sensor goes offline for 60 s in every 5 minutes,
# and sends the readings it kept when it comes back; a firmware update on line 1 sends celsius as text for 45 s.
p() { mosquitto_pub -h "${BROKER:-localhost}" -t "$1" -m "$2"; }
n=0; held=0
while true; do
  t=$(date +%s); n=$((n + 1))
  off=$(( (t % 300) < 60 )); bad=$(( ((t + 150) % 300) < 45 ))
  c1="2$((RANDOM % 4)).$((RANDOM % 10))"
  if [ $bad -eq 1 ]; then p factory/line-1/temperature "{\"sensor\":\"t1\",\"celsius\":\"$c1 C\",\"firmware\":\"2.4.0\"}"; else p factory/line-1/temperature "{\"sensor\":\"t1\",\"celsius\":$c1,\"firmware\":\"2.3.1\"}"; fi
  if [ $off -eq 1 ]; then held=$((held + 1)); [ $((n % 6)) -eq 0 ] && p factory/alarms "{\"code\":\"sensor_offline\",\"sensor\":\"t2\",\"line\":2}"
  else
    while [ $held -gt 0 ]; do p factory/line-2/temperature "{\"sensor\":\"t2\",\"celsius\":2$((RANDOM % 4)).$((RANDOM % 10)),\"buffered\":true}"; held=$((held - 1)); done
    p factory/line-2/temperature "{\"sensor\":\"t2\",\"celsius\":2$((RANDOM % 4)).$((RANDOM % 10))}"
  fi
  p factory/line-1/vibration "{\"sensor\":\"v1\",\"mm_s\":$((RANDOM % 4)).$((RANDOM % 10))}"
  [ $((n % 8)) -eq 0 ] && p factory/press-3/status "{\"press\":3,\"state\":\"running\",\"strokes\":$n}"
  if [ $((n % 3)) -eq 0 ]; then
    b=$((n / 3)); p factory/batch/started "{\"batchId\":\"B-$b\",\"line\":$((b % 2 + 1)),\"units\":$((RANDOM % 40 + 10))}"
    [ $b -gt 4 ] && p factory/batch/inspected "{\"batchId\":\"B-$((b - 4))\",\"passed\":true}"
    [ $b -gt 9 ] && p factory/batch/packed "{\"batchId\":\"B-$((b - 9))\",\"pallet\":\"P-$((RANDOM % 90 + 10))\"}"
  fi
  sleep 0.3
done

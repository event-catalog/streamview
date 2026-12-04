# Makes a CloudEvent for streamview from each line of `vercel logs --json`.
#
#   vercel logs requests --json | jq -c -f vercel.jq | streamview serve -
#
# It reads the three sources of `vercel logs`: requests, function-invocations, and runtime.
# - The channel is the source: cdn for requests, fn for function invocations, log for runtime logs.
# - The lane of a function is its route, for example /api/checkout.
# - A request that ran a function is not shown, because its function invocation has the same route and status.
#   The other requests are static files, redirects, and requests that get 404.
# - A status of 500 or more adds " error" to the lane, so the lane is red.
# - The lane of a log line is its level: info, warning, error, or fatal.
# - The correlation ID is the request ID. Click a function, and streamview shows its log lines.
# The summary line at the end of each command has no timestamp, so the filter skips it.
select(.data.timestamp? != null)
| .type as $kind
| .data as $record
| select($kind != "request" or ((($record.pathType // "") | test("func")) | not))
| (if $kind == "request" then "cdn" elif $kind == "invocation" then "fn" else "log" end) as $channel
| (if $channel == "log" then ($record.level // "info")
   elif $record.httpStatus == 404 then "404 not found"
   elif $channel == "cdn" then (if ($record.pathType // "") == "redirect" then "redirects" else "static files" end)
   else ($record.route // $record.requestPath // "/") end) as $lane
| {
    specversion: "1.0",
    id: ($record.invocationId // "\($record.requestId)-\($kind)-\($record.timestamp)-\(($record.message // "") | tostring | .[0:32])"),
    source: "vercel://\($record.projectId)",
    type: (if ($record.httpStatus // 0) >= 500 then "\($lane) error" else $lane end),
    channel: $channel,
    time: $record.timestamp,
    correlationid: $record.requestId,
    icon: ({cdn: "🌐", fn: "λ", log: "📜"}[$channel]),
    datacontenttype: "application/json",
    data: $record
  }

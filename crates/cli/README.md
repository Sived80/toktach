# The command line

monitor-cli reads the same catalog and the same routes as the window, and prints what it finds. scan tells what is present, plan which route each AI would use, status reads the automatic local routes.

## In detail

When JSONL deduplication is enabled, every selected key component must exist and be non-null. Otherwise the record is preserved, is not added to duplicate memory, and increments `dedupe_missing`. A positive counter means totals may still include duplicates whose identity could not be established. Complete keys retain their existing type-sensitive comparison, including zero, false and empty-string values. Without `--dedupe`, the counter is zero.

JSONL windows use whole Unix seconds and the interval `(now - duration, now]`: the lower edge is excluded, now is included, and a zero-duration window is empty. Fractions are floored; RFC 3339 offsets are normalized. Usable rows beyond the reference second increment `future_time` and are excluded before deduplication, without clamping their timestamp or occupying duplicate memory. There is no extra clock-skew allowance at this resolution. Out-of-range numeric timestamps increment `no_time`. Very large integer timestamps and window lengths retain exact boundaries.

A JSONL run reads the newest files first, within limits on bytes, files and folder entries. `files_cut` counts files read only in their last part, `files_over_limit` counts recent files not read, and `listing_cut=true` means the folder held too many entries to list. Any of these, or a non-zero `dedupe_full`, means the totals may not be exact.

`--pin AI=ROUTE` is an exclusive choice for that provider: a failed, blocked or nonautomatic pinned route does not authorize an alternative. An unknown pin for a present provider yields no executable route; `plan` reports `unknown_pin` and `status` skips it. Omit the pin to restore normal ranked selection and fallback. Presence checks may still probe known local ports; a blocked pin does not send application HTTP reads for that provider.

An HTTP success is not necessarily data. `status` stops at the first route that gives at least one requested value, including a real zero, and prints other fields as `absent`. When a route answers without any usable value, it prints `empty_trying_next` and reads the next route; values from different routes are never merged.

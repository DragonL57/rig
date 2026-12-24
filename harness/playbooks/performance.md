---
version: 1
---

# Performance

Use this playbook when a task changes a request path, loop, query, index, cache, batch, concurrency limit, benchmark, startup or bundle step, or a latency, memory, or scale limit, or makes a performance claim. An unchosen default that breaks a rule here is a `must-fix`; a deliberate project choice that differs is a `user decision` with its options and costs, recorded in the project knowledge file.

## Sketch before code

In the plan, name each:
- workload: the command and representative input that reproduce the slow or claimed case, with its data size and shape;
- baseline: the measured number before the change, its unit (wall time, CPU, peak memory, p50, p95, or p99), the command that produced it, and the environment;
- budget: the target number and percentile, or the recorded scale limit, and where the number comes from;
- hot path: the measured function, query, or I/O step that owns the largest share, with its share, call count, and distinct inputs;
- order: the structural fix first (removed work, data structure or algorithm, query or index, batching, bounded concurrency, cache), then constant-factor tuning; the cheaper option rejected and its cost;
- scale: the input size and concurrency the change targets, what 10x does, and the bound on queues, pools, memory, retries, and payloads;
- evidence: the check command, warmup, run count, behavior check for output, order, writes, and exceptions, and the memory check.

## Measure, change, verify

1. **Measure before changing.** Run the workload for the baseline and record the command and the number. When a task claims a result with no baseline, report the claim as unverified and measure first.
2. **Attribute the cost.** Use a CPU profile or flame graph for compute, a trace, off-CPU profile, or query log for waiting, and a startup or bundle report for load cost. Compare share, self time, call count, and distinct inputs. Pick the largest measured contributor; a waiting function is not fixed by tuning CPU.
3. **Change one thing.** Apply one idea per attempt in the sketch's order. Remove work first, then fix the complexity or data structure, then the query or access path, then batch or overlap independent I/O inside a fixed pool, then cache with an owner, invalidation, and size limit. Tune a constant factor only in the loop the profile shows.
4. **Preserve behavior.** Keep output, order, duplicate identity, exceptions, and writes identical. Add the edge or repeated-input case the change touches to the tests or replay and run them.
5. **Verify the claim.** Run the baseline and candidate in one session, interleaved (original, candidate, second original), in fresh processes after a warmup. Compare medians with a 95% interval: the lower bound must clear the larger of the observed run-to-run noise and the minimum gain. Default to 7 runs per side and extend once to 21 when the interval misses; when no target is set, use a 3% minimum gain and a 15% maximum memory growth. Override these in the plan with the reason. Check peak memory and output parity. Report an inconclusive result as inconclusive and keep earlier runs visible. One run, a sequential comparison, or a microbenchmark of one function is not evidence for a workload claim.
6. **Record and guard.** Put the command, before and after numbers, interval or spread, memory, environment, and limits in the task notes. When the repository's checks cover the workload, add the benchmark or regression check with the plan's threshold so a later change cannot regress it silently.

## Browser and device

When the product runs in a browser or on a device:
- measure the interaction the user performs on the slowest supported device class and network profile, and record both in the plan's baseline; a server or desktop request time does not prove interaction speed;
- when the plan sets no target, use the 75th percentile of page loads: Largest Contentful Paint at or under 2.5 s, Interaction to Next Paint at or under 200 ms, and Cumulative Layout Shift at or under 0.1, and override these in the plan with the reason;
- show visible feedback for an action within 100 ms, keep one main-thread task under 50 ms, and keep a 60 Hz frame under 16.7 ms, and override these in the plan with the reason;
- for a native app, set cold and warm start targets in the plan and measure to first frame on the slowest supported device.

## Red flags

- **Quadratic or repeated scan on growing input**: a nested loop over the same rows, a linear search (`find`, `indexOf`, `includes`) inside a loop or per request, or the same sort or filter repeated. Check: name the growth rate and the input size that triggers it, measure the growth, and use a set, map, index, or one pass where the measured share warrants it.
- **N+1 query or round trip**: a query, HTTP call, or file read inside a loop or serializer that a join, eager load, batch, or page replaces. Check: count the queries or round trips for one request and show the count after the change.
- **Missing access path**: a `WHERE`, `ORDER BY`, `JOIN`, or unique lookup on an unindexed column, or a query with no matching index. Check: run the query plan (`EXPLAIN`) or query log and quote the index used.
- **Cache without a contract**: a cache with no owner, invalidation, TTL, size limit, or miss path; a cache keyed by mutable per-request state; a cache that can serve stale data. Check: name the key, owner, invalidation, size limit, and miss path, and add a stale or negative-path test. `{{RIG_HOME}}/playbooks/architecture.md` owns the premature-cache decision.
- **Serial independent I/O**: independent reads, calls, or writes awaited one after another, or a fan-out that waits on the slowest call. Check: time the stage before and after, show the overlap, and bound the pool with timeouts.
- **Unbounded work or queues**: an unbounded queue, batch, page, retry, or payload; a request with no timeout; a retry with no cap, backoff, or jitter; reading a whole file or response into memory. Check: name the bound, the timeout, and what happens at saturation (shed, reject, or back-pressure).
- **Blocked loop or lock held across I/O**: synchronous I/O or CPU-heavy work in a request handler, or a transaction or mutex held during a network call. Check: quote the hold time and the requests or workers blocked behind it.
- **Churn in the hot loop**: string concatenation, repeated parsing or serialization per item, a copy per record, or a per-row object for a bulk pass. Check: allocation profile, sample, or loop timing showing the removed work.
- **Startup and payload cost**: eager imports, unused modules or data loaded at boot, unminified or unbundled client assets, or per-request work that can run at build time. Check: cold-start time or bundle size before and after, with the lazy or build-time path named.
- **Unmeasured claim or gamed benchmark**: a speedup claim with no baseline, no percentile, no memory reading, a changed workload or output, a warmup only for the candidate, or a lowered threshold. Check: quote the baseline and verify evidence; report a missing one as unverified.
- **Premature distribution or tuning**: a cache, queue, worker pool, or second service built for an unmeasured limit, or micro-optimization of code that owns no measured share. Check: quote the profile share or measured limit that justifies the change; `{{RIG_HOME}}/playbooks/architecture.md` owns the premature-distribution rule.
- **Main-thread long task or row dump**: a synchronous task that blocks input, a read-then-write layout loop, work on the UI thread that a worker or yield point could split or move, or every row of a long list or table mounted at once. Check: browser trace or device profiler showing long tasks, dropped frames, or interaction latency before and after, and the worker, yield, batched layout, or visible-window path that replaced it.
- **Client request waterfall or render-blocking load**: first content waiting on a script chain and then sequential data requests, a render-blocking script, style, or font, the same resource fetched by several components on one view, or an immutable asset served without a long cache header. Check: browser network trace with request start and finish times, the response cache header before and after, and the removed hop, parallelized fetch, preloaded critical asset, or deduplicated request.
- **Unsized media or async content**: an image, video, embed, ad, web font, or async panel without reserved dimensions or fallback metrics. Check: layout shift measurement on the target viewport and network profile before and after, with the reserved dimensions or font fallback metrics named.
- **Oversized or eager media**: a full-size image rendered small, a legacy or oversized image or video format, or offscreen media loaded eagerly. Check: transfer bytes, pixel dimensions, and lazy-loading before and after.
- **Retained resource or hidden work**: an event listener, observer, subscription, timer, interval, worker, object URL, or connection not disposed on unmount or close, or polling, animation, or network work that continues while the interface is hidden or backgrounded. Check: a memory profile across repeated open and close cycles and a trace while hidden or backgrounded showing the disposed resource or stopped work.

---
name: forge-performance
description: Investigate or verify a measurable Forge bottleneck, resource regression or performance claim. Skip ordinary edits with no plausible effect on the target workload.
---
# Investigate performance

One hypothesis, one workload and the same correctness checks from beginning to end.

1. **Before editing, write down** the symptom a user notices, the workload, the primary metric, what must stay correct and the smallest improvement worth having.
2. **Measure the baseline and find the dominant cost.** Repeated work, copies, subprocesses, polling, disk, network, waiting for locks: look in the order the evidence points to, not in this one.
3. **Change one thing.** Run `make test`, then the same workload again. Keep the toolchain, build profile, hardware, model revision and cache state comparable. Alternate the order of baseline and candidate if the machine drifts.
4. **Report** baseline, candidate, number of samples, variation, absolute and relative change, what got worse and the limits of the measurement. Keep simulated and real results apart. When the difference cannot be told from noise, the result is **inconclusive**.

## Measure the right thing

| Question | Measure | Keep equal |
| --- | --- | --- |
| Does collecting status slow the dashboard? | Time of a snapshot, subprocesses started, CPU when idle | Recorded metrics, interval, missing sources |
| Is verifying a file faster? | MiB/s and peak resident memory | File, digest, release build, declared cache state |
| Is a switch faster? | From the request to verified readiness, split into drain, stop and load | Engine, weights, initial state, no overlapping models |
| Does monitoring disturb inference? | Engine throughput with monitoring on and off | Workload, interval, engine parameters |

- Give the median and the spread. A tail percentile needs enough observations: a handful of model starts has no p99.
- There is no fixed threshold. A small regression that repeats matters more than a large one that is noise.
- A faster command line is not faster inference. Do not claim it.
- Time on the GPU needs the person's permission: it may stop the model they are using.
- Unsafe code is not an option, whatever the profile says.

## Example

> **Claim:** `forge start` got 40% faster by accepting the first HTTP 200.
>
> **Rejected.** The engine answers 200 while it still loads the weights, so the measurement stops before the model can answer. RFC-0003 records this error, and `start_waits_for_the_weights_not_just_for_an_answer` fails with the change.

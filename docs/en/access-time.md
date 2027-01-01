# Endpoint schedules and duration limits

2026-12-31 · P2fc · [中文](../access-time.md)

Expand **Time constraints** in Access. Choose either endpoint and add an inclusion list, an exclusion list or a duration limit. Compute and add the result to the floating timeline. Hover to inspect constraints and select a clip to move the 3D clock. The web client replays saved tracks. Projects store `filters.temporal` and recompute against the current revision on reopening.

## Reproduce a 60 ms outage

Run `scenario.sample` and pass these arguments to `access.compute`. This example isolates scheduling with Earth obstruction disabled. Add the line-of-sight and elevation constraints required for a real link.

```json
{
  "from": "ISS (ZARYA)",
  "to": "GPS BIIR-5",
  "startMinutes": 0,
  "stopMinutes": 2,
  "stepSeconds": 120,
  "toleranceSeconds": 1,
  "searchMode": "fixed",
  "constraints": [
    {"type":"intervals","endpoint":"from","action":"include","windowsMinutes":[[1,1.5],[0.1,0.6],[0.5,1]]},
    {"type":"intervals","endpoint":"to","action":"exclude","windowsMinutes":[[0.2,0.201],[0.8,1]]},
    {"type":"duration","endpoint":"from","minSeconds":6,"maxSeconds":30}
  ]
}
```

The source allows [0.1, 1.5) minutes after merging. Two outages at the destination split this into windows of 6, 35.94 and 30 seconds. The upper limit removes the middle window. Remove the final constraint to see the 60 ms gap inside a single 120 s step.

## Timing and boundaries

- Both endpoints use the scenario epoch. Offsets in minutes can be negative. Each pair must be strictly increasing after conversion to TAI nanoseconds and includes only its lower endpoint. Merge overlapping and adjoining intervals within a list. Complement excluded lists within the analysis domain and intersect all lists. Apply simultaneous switches together. Each solve allows up to eight temporal constraints and each list takes 1 to 128 pairs.
- Each split window is tested independently by estimated duration. Supply at least one nonnegative inclusive bound in seconds. Omit unused bounds. For critical thresholds also inspect `duration.minNs` and `maxNs` on each event.
- `stateContext.access.temporal` records the model, initial availability and effective interior switch count. Known edges carry the original constraint indices, `cause=timeInterval`, zero TAI bracket width and zero radius. Analysis clips take precedence and have a null radius. Geometric crossings retain numerical brackets. The `timing.crossings` count includes scheduled edges.
- Fixed and adaptive searches evaluate known cuts. A matching TAI tick reuses a grid probe. Extra probes count toward `search.refinements`. Propagation and data coverage must span even excluded times. Known cuts cannot guarantee discovery of every brief geometric event.
- For access or AER reports reuse the range, constraints, step and matching `expectedContextSha256`. Replay checks the full bracket span and duration. Rust consumers should handle `AccessConstraint::Temporal` and explicitly clone reused `TrackFilters`. Older projects default to no schedule.

## Verification scope

The reference for intervals and duration is [Ansys STK Temporal Constraints](https://help.agi.com/stk/Content/stk/constraints-03.htm). Separate light-time clocks, recurring daily schedules and external interval files remain unsupported. The Lean theorem `Stkcraft.access_temporal` verifies integer interval intersection, difference and equivalent duration bounds. Floating-point conversion to ticks, the search implementation and the full algorithm remain unproved. Numerical STK comparison is pending.

# Endpoint schedules and duration limits

2027-01-01 · P2fd · [中文](../access-time.md)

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

## STK interval files

In the desktop Access panel, expand **Time constraints**, then choose **Include** or **Exclude** on either endpoint. Use the import icon to replace the selected list from a local `.int` file. A read error or a change of scene during file selection leaves the draft intact. Review the times, compute access and save the track. The copy icon copies the list or current solved windows as UTCG text.

In the web viewer select a lane and open the window inspector. The download icon by the table exports all pages of the selected projection, preserving gaps inside groups. The separate JSON download retains the full result. Both check the active session and project. The web viewer replays saved tracks read-only.

Pass these arguments to the local MCP or Rust command `access.intervals.import`. It accepts inline file contents only.

```json
{"text":"stk.v.13.1\nBEGIN IntervalList\nBEGIN Intervals\n12 12.06\nEND Intervals\nEND IntervalList","endpoint":"to","action":"exclude"}
```

Check `sourceSha256` against the original bytes and review `origin` and `scenarioEpochTai`. At that same scenario epoch, append `constraint` to the `access.compute` constraints or the track's `filters.temporal`. This example removes 60 ms starting 12 seconds after epoch. Call `access.intervals.export` with `{"format":"utcg","windowsMinutes":[[0.2,0.201]]}` for `text` and `sha256`. Choose `epochSeconds` for relative output. Keep the report separately for solver uncertainty.

- In the [STK 13.1 interval specification](https://help.agi.com/stk/13.1.0/Content/stk/importfiles-04.htm), `ScenarioEpoch` gives the file its own Gregorian UTC reference. Without this keyword, numeric seconds use the scenario epoch. `DateUnitAbrv UTCG` uses quoted Gregorian UTC pairs. Use up to nine decimals. Local clocks and scientific notation are unsupported.
- `stkcraft_formats::stk_int` accepts ASCII, version stamps 4.0 through 13.1, 4 MiB, 4,096 bytes per line and up to 20,000 pairs. Access commands accept up to 65,536 input bytes and 1–128 pairs. Optional strings only contribute to `rowsWithData`. Pointing, target and display attributes are discarded. Import refuses minute offsets that cannot preserve the exact TAI nanosecond.
- Saved filters follow the scenario epoch. To retain absolute times after moving the epoch, reimport a file with an explicit clock.

## Verification scope

The reference for intervals and duration is [Ansys STK Temporal Constraints](https://help.agi.com/stk/Content/stk/constraints-03.htm). Separate light-time clocks and recurring daily schedules remain unsupported. The Lean theorem `Stkcraft.access_temporal` verifies integer interval intersection, difference and equivalent duration bounds. `Stkcraft.interval_file_epoch` checks preservation of instants, duration and membership when rebasing integer ticks. Parsing, floating-point conversion to ticks, the search implementation and the full algorithm remain unproved. Numerical comparison and file exchange with a live STK instance are pending.

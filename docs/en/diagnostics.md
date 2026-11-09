# Runtime diagnostics

The native desktop app and CLI write local JSON Lines records. On Windows the default is `%LOCALAPPDATA%/STKCraft/logs`; elsewhere the directory is `XDG_STATE_HOME/stkcraft/logs` or `~/.local/state/stkcraft/logs`. `STKCRAFT_LOG_DIR` overrides it. The desktop app fails to start if it cannot create the log; the CLI reports the error on stderr and continues. Write failures go to stderr. Logs are never uploaded automatically.

Each process creates a separate session. Records carry version, session, sequence, UTC and event type. Each session rotates across three files of at most 10 MiB each. Old sessions are not removed automatically; users may clean them up. Missing sequence numbers can indicate rotation or write failure. These records are not a tamper-evident audit chain.

- `command.finish`: registered command, result, error category, duration, scenario revision and kernel generation; excludes parameters, object names, tokens, AI text and file paths.
- `scene.snapshot` / `scene.error`: kernel hashes, catalog bodies with and without kernel states, TAI as integer seconds and nanoseconds, double-precision ET, axes, origin, units, and the selected LSK hash, origin and unverified model accuracy. Identical scene results are not recorded on every frame; command records also include the exact current TAI.
- `trajectory.sample` / `trajectory.error`: host, exact TAI, sampled interval, gaps, unavailable reasons, LSK identity and used SPK file hashes. SPK sources are aggregated across the track, **not proven per sample**; the provenance of cached current-epoch rebasing still requires the unified state service.
- `screenshot.refused`: records catalog body, parent, epoch and scenario/kernel generation when headless or control screenshots reject an incompatible body/parent source, without a file path. Other screenshot failures are not all covered yet.
- `visualization.snapshot`: view, focus, object and path counts, structured unavailable reasons and unstructured notice count; identical results are deduplicated and project object names are omitted.

SHA-256 identifies file content; it does not establish the publisher or physical accuracy. Logging does not yet cover every render, background load, illumination, WASM or crash path, and does not verify BCRS/GCRS scaling, trajectory values, data authority or solar illumination. Log presence alone does not prove correctness. Add events and independent reference checks as those paths are completed, and update this document.

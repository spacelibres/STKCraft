# Bound AI test-server waits

**Goal:** Prevent the local HTTP fixture from hanging the workspace quality gate when a client does not connect.

1. [x] Reproduce the unbounded accept with a no-client regression that fails within four seconds.
2. [x] Bound the local fixture's accept wait and require the timeout test to verify the request reached the server.
3. [x] Run the full gate with normal parallelism, record verification in both changelogs, increment PATCH and commit. Clean the dedicated target after verification.

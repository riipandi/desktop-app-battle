# Glossary

Terms as this project uses them. The authoritative definitions of scenario fields are in
`docs/scenario-schema.md`; this list is for explaining them to a person.

| Term                     | Meaning here                                                                                                  |
| ------------------------ | ------------------------------------------------------------------------------------------------------------- |
| Key                      | The short framework id used everywhere: `rune`, `cpui`, `gpui`, `gpui-fast`                                   |
| Bench app                | `apps/<key>-bench`, the test app built in one framework                                                       |
| Pin                      | The exact framework version used: a crates.io version with `=` or a full git commit                           |
| Test app spec            | `docs/test-app.md`: phase 1 (items 1 to 10), phase 2 (items 1 to 21), packaging, screenshots                  |
| Item                     | One numbered requirement in the spec; "item 3" is phase 1 item 3, "phase 2 item 13" the web view              |
| Ledger                   | `docs/LEDGER.md`, the status of every item per framework                                                      |
| `done`                   | Built and verified                                                                                            |
| `partial`                | Built and working, with a recorded gap (a KI number says what is missing)                                     |
| `gap`                    | The framework cannot do it at the pinned version; the app works without it                                    |
| KI                       | A numbered entry in `KNOWN_ISSUES.md`: a problem, its framework, status, and evidence                         |
| Scenario                 | A fixed task the app runs itself with `--scenario=<name>`, printing one JSON line of measurements             |
| First frame              | Time from process start to the first frame presented on screen                                                |
| Presented frame          | A frame that reached the screen, not only one that was drawn; "visible" times stop there                      |
| Frame time p50, p95, p99 | The 50th, 95th, 99th percentile of the time between presented frames; 16.7 ms is one frame at 60 Hz           |
| Dropped frame            | A frame that missed its display refresh                                                                       |
| Median, p95              | The middle run and the run 95% of runs are faster than, over the measured runs                                |
| Warm-up run              | A run before measuring, not recorded, so caches and the OS settle                                             |
| RSS                      | Resident memory of the process, in bytes                                                                      |
| Idle CPU                 | Average CPU percent over 10 s with no input; near 0 is the goal                                               |
| Cold and warm start      | Start after `sudo purge` (file caches emptied) versus a normal repeated start                                 |
| Edit-to-screen           | Time from a code change to seeing it: incremental build plus launch, or hot reload                            |
| Tray-only mode           | The app runs without a Dock icon and is absent from Cmd+Tab ("Hide from Dock")                                |
| Keep Running When Closed | Closing the main window leaves the app running in the Dock and tray                                           |
| Seed database            | `results/tmp/seed.db`, the deterministic SQLite data every app reads                                          |
| Fixture server           | `scripts/http-server.py`, a local HTTP server so network noise never enters the numbers                       |
| Quick benchmark          | A short run (few runs, few scenarios) to spot problems; never used to rank                                    |
| Full benchmark           | 3 warm-up and 20 measured runs per scenario on AC power, plus the `sudo` steps; the basis of `docs/REPORT.md` |
| Parity                   | The apps implementing the same spec the same way; `make parity` checks it                                     |
| Friction log, DX notes   | The running log of problems hit while building, in each research note; DX scores come from it                 |
| GPUI Fast                | `gpui-fast`, Longbridge's fork of Zed's GPUI, compared as a variant next to GPUI 0.2.2                        |
| Retained Mode            | GPUI Fast reuses views, layout, and text that did not change; state read outside entities needs `cx.notify()` |
| Scroll layers            | GPUI Fast reuses cached GPU tiles and list rows while scrolling                                               |
| Vendor                   | `vendor/<key>`, a read-only clone of the framework for reading its source                                     |

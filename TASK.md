# caravan-services

Projenin servislerini birlikte çalıştırır.

## Requirements

- Read services from a TOML file: command, directory, environment, dependencies, optional ready check by TCP port.
- Start in dependency order; reject cycles with a message that shows the cycle.
- One `ratatui` screen with a list, per-service logs and keys to stop, start and restart one service; a plain output mode when there is no terminal.
- Stop the whole process group of every service on normal exit, Ctrl-C and error. Test that no child process is left behind.
- Bound the log kept in memory.
- `restart = "on-failure"`: restart with a growing delay and an upper limit, never a service that the user stopped.
- Ready check by HTTP (`ready_http`) and one-off jobs that must finish first (`once`).
- Read the config again without closing the program; a broken file leaves the old config in use.
- A GPUI window behind the `gui` feature, opened with `--gui`: services with state, port and uptime, process id, dependencies and restart count, buttons to start, stop and restart one or all of them, the log of one or all services, log search. It looks like a modern desktop application, in light and dark, wide and narrow. It shares its logic with the terminal screen. Test that no process is left behind however the window closes.

## Done

Every check in `CLAUDE.md` passes, the program was run and its output seen, the README is complete, and a pull request to `main` is open with its CI green.

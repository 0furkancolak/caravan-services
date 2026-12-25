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
- Repeat the ready check while a service runs (`health_interval_secs`). A service that no longer answers is restarted with `restart = "on-failure"`, and marked otherwise.
- More settings, all optional, so that old config files keep working: `env_file`, `groups`, `watch` (restart after a file change) and `url` (open in the browser).
- `--only` and `--group` start a part of the services with everything they depend on. `check` shows the start order, `init` writes a sample.
- Restart one service together with everything that depends on it, also through finished one-off jobs, which run again. Services that the user stopped stay stopped.
- Measure CPU and memory of each process group. Name the process that holds a busy port. Keep a history of starts, failures and restarts.
- `--log-dir` writes the output to files of a limited size. The plain mode colors the names on a terminal and reads the config again on `SIGUSR1`.
- Test every way to restart for processes that stay behind. Never show commands or environment values.
- A GPUI window behind the `gui` feature, opened with `--gui`: services with state, port and uptime, process id, dependencies and restart count, buttons to start, stop and restart one or all of them, the log of one or all services, log search. It is a live map: services are nodes in layers, dependencies are arrows that fill during the start and show where a failure spreads. Logs are in a drawer with an adjustable height and several tabs, with a filter by text or pattern, a jump to errors and copying. A line on a single edge is never combined with rounded corners. It has its own look, in light and dark, wide and narrow, and works with the keyboard. It shares its logic with the terminal screen. Test that no process is left behind however the window closes.
- Ready for a public release: a logo, a license, an English README, and `packaging/package.sh`, whose program holds no path of the computer that built it. A double click on the macOS application, or `--choose`, asks for the config file and runs nothing before the user has seen its services and confirmed them. A program that is missing from `PATH` is explained.

## Done

Every check in `CLAUDE.md` passes, the program was run and its output seen, the README is complete, and a pull request to `main` is open with its CI green.

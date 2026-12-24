# caravan-services

Projenin servislerini birlikte çalıştırır.

## Requirements

- Read services from a TOML file: command, directory, environment, dependencies, optional ready check by TCP port.
- Start in dependency order; reject cycles with a message that shows the cycle.
- One `ratatui` screen with a list, per-service logs and a restart key; a plain output mode when there is no terminal.
- Stop the whole process group of every service on normal exit, Ctrl-C and error. Test that no child process is left behind.
- Bound the log kept in memory.

## Done

Every check in `CLAUDE.md` passes, the program was run and its output seen, the README is complete, and a pull request to `main` is open with its CI green.

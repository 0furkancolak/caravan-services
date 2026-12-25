# Changelog

## 0.1.0 (not released yet)

First version.

- Starts the services of a TOML file in the order of their dependencies and stops every process group on the way out.
- Ready checks by TCP port or HTTP, repeated while a service runs if wanted. One-off jobs such as migrations.
- Restarts after a failure, after a file change, or together with everything that depends on a service.
- A terminal screen, plain lines for pipes and CI, and an optional window with a list of the services, the details and the log of the selected one.
- `check`, `init`, `--only`, `--group`, `--log-dir` and `--choose`.

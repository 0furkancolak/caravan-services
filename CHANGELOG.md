# Changelog

## 0.3.0

- The window tells when a new version is out, and installs it when you click. The daily look can be turned off in the menu

## 0.2.0

- The licence is Apache-2.0 instead of MIT
- A disk image (`.dmg`) for Mac, setup program for Windows and a `.deb` package for Debian and Ubuntu
- The macOS package also runs on Macs with an Intel processor.
- A package for Windows (x86_64), with the window.
- Installation with Homebrew and Scoop.

## 0.1.0

First version.

- Starts the services of a TOML file in the order of their dependencies and stops every process group on the way out.
- Ready checks by TCP port or HTTP, repeated while a service runs if wanted. One-off jobs such as migrations.
- Restarts after a failure, after a file change, or together with everything that depends on a service.
- A terminal screen, plain lines for pipes and CI, and an optional window with a list of the services, the details and the log of the selected one.
- `check`, `init`, `--only`, `--group`, `--log-dir` and `--choose`.

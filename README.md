<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="Logo of Caravan Services">

<h1>Caravan Services</h1>

Starts the services of your project in the right order from one file, shows their logs together and stops everything when you quit.

[Website](https://caravan-services.nafru.com/en/) | [Download](https://github.com/0furkancolak/caravan-services/releases/latest) | [Sponsor](https://github.com/sponsors/nafrucom)

English | [Türkçe](README.tr.md) | [Deutsch](README.de.md)

[![Latest release](https://img.shields.io/github/v/release/0furkancolak/caravan-services?label=release)](https://github.com/0furkancolak/caravan-services/releases/latest)
[![State of the CI](https://github.com/0furkancolak/caravan-services/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/caravan-services/actions/workflows/ci.yml)
[![Licence: Apache-2.0](https://img.shields.io/badge/licence-Apache--2.0-blue)](LICENSE)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/ekran-koyu.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/ekran.png">
  <img src="docs/ekran.png" alt="The window of Caravan Services: a list of nine services with state, health, port, CPU and memory, the details of the api service on the right and its log below">
</picture>

## Four terminals and the right order

First the database, then the migration, then the API, then the front end. Start one too early and it fails to connect. In the evening you close them one by one, and the one you forget still holds its port the next morning.

Caravan Services reads the order from a file, waits until each service is really ready and puts the logs on one screen. When you quit, it stops everything it started, child processes included. The commands run directly on your computer, without images. If you need isolation, Docker Compose fits better.

## Features

- **Waits until a service is ready.** A port opens, a local address answers, or a one-off job such as a migration ends.
- **Restarts when it should.** After a failure, after a change in watched files, or together with everything that depends on it.
- **Starts only a part.** `--only api` starts `api` and what it needs, `--group` does the same for a group.
- **Names whoever holds a port.** `port 5432 is already in use by postgres (process 812)`.
- **Shows what each service uses.** State, health, port, uptime, CPU and memory, children included.
- **Reads new settings without a stop.** Unchanged services keep running.
- **Three ways to look at it.** A terminal screen, plain lines for pipes and CI, and a window with a log filter.
- **Keeps logs if you want.** `--log-dir logs` also writes a file for each service.

## Install

All packages include the window.

### macOS

With [Homebrew](https://brew.sh). The Mac package runs on Apple Silicon and Intel.

```sh
brew install --cask 0furkancolak/tap/caravan-services
```

### Windows

With [Scoop](https://scoop.sh):

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install caravan-services
```

### Installers

[The page of the latest release](https://github.com/0furkancolak/caravan-services/releases/latest) has `.dmg` for Mac, `-setup.exe` for Windows and `.deb` for Debian and Ubuntu, and a `.tar.gz` for other Linux systems. The Mac package is signed and approved by Apple. The Windows file is not signed, so Windows warns when it is opened.

### From source

With a current stable Rust (tried with 1.101):

```sh
git clone https://github.com/0furkancolak/caravan-services
cd caravan-services
cargo install --path . --locked                  # terminal only
cargo install --path . --locked --features gui   # with the window
```

The packages that Linux needs for the window are in [the reference](docs/usage.md#installation-details).

## Quick start

Describe your services in `caravan-services.toml`:

```toml
[services.db]
command = "postgres -D data"
ready_port = 5432

[services.migrate]
command = "npm run migrate"
once = true
depends_on = ["db"]

[services.api]
command = "npm run dev"
ready_http = "http://127.0.0.1:3000/health"
restart = "on-failure"
depends_on = ["migrate"]
```

```sh
caravan-services init         # writes a sample file, never over an existing one
caravan-services check        # checks the file and shows the order of the start
caravan-services              # starts everything
caravan-services --only api   # starts api and what it depends on
caravan-services --gui        # the same in a window
```

In the terminal screen, `r` restarts the selected service, `s` stops or starts it, `a` shows all logs together, `R` reads the file again and `q` stops everything and quits. The window has the same actions as buttons and keys. An app opened with a double click asks for the file first, and no command runs before you press "Start".

## Limits

- **What a service prints is shown as it is, secrets included.** The program itself never shows commands or environment values.
- If the program is killed with `SIGKILL`, the services stay behind, except on Windows. A process that leaves its process group, for example with `setsid`, is not stopped.
- `once` jobs run again when a service they depend on is restarted together with its dependents, so they should be safe to repeat.
- A container that ignores `SIGTERM` can go on after `docker run` was killed. `docker run --rm --init` helps.
- Ready checks reach local addresses only, without HTTPS.
- Tried on macOS 27.3 on an Apple M4. Installing the packaged app, opening a real browser, a real Intel Mac and older versions of macOS were not tried.
- **Nobody has used it on Windows by hand yet**, and Docker was not tried there. Commands must be a single line on Windows.
- On Windows, a browser that a service opens itself ends together with that service. Closing the console window leaves about five seconds for stopping, `q` and `Ctrl+C` have no such limit.
- The present look of the window has not been tried on Linux. Wayland and a real graphics card were not tried either.

[All limits](docs/usage.md#limits)

## Documentation

- [Detailed reference](docs/usage.md): every field of the file, all keys, exit codes, how it works and all limits
- [Changelog](CHANGELOG.md)

## Contributing

Bugs and ideas are welcome in [the issues](https://github.com/0furkancolak/caravan-services/issues). `cargo test` runs the tests. A security problem does not belong in a public issue. [SECURITY.md](SECURITY.md) says how to report it privately.

## Support

If Caravan Services is useful to you, you can support it on [GitHub Sponsors](https://github.com/sponsors/nafrucom). Every feature stays free either way. For anything else there is [the contact page of Nafru](https://nafru.com/en/contact).

## Licence

[Apache-2.0](LICENSE). The licences of the software inside are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).

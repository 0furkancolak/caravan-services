<img src="assets/logo/logo.svg" alt="" width="112">

# caravan-services

[Türkçe](README.md)

Runs the services of a project together. It reads them from a TOML file, starts them in the order of their dependencies, shows their logs in one terminal screen or in a window, and stops every process group that it started on the way out.

![The window: a list of the services, the log of the selected one and its details](docs/ekran.png)

## Install

**macOS**, with [Homebrew](https://brew.sh). The package runs on Apple Silicon and Intel:

```sh
brew install --cask 0furkancolak/tap/caravan-services
```

The package for **Linux** is on the Releases page.

**Windows**, with [Scoop](https://scoop.sh):

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install caravan-services
```

Installers are on [the page of the latest release](https://github.com/0furkancolak/caravan-services/releases/latest): `.dmg` for Mac, `-setup.exe` for Windows, `.deb` for Debian and Ubuntu. The Windows file is not signed, so Windows warns when it is opened.

From source, with a current stable Rust:

```sh
cargo install --path . --locked                  # terminal only
cargo install --path . --locked --features gui   # with the window
```

Building the window on Linux needs `libxkbcommon-x11-dev`, `libwayland-dev` and `libfontconfig-dev`. Running it needs a Vulkan driver, for example `mesa-vulkan-drivers`.

`packaging/package.sh` builds an archive in `dist/`. On macOS it holds `caravan-services.app`, on Linux a menu entry in `share/`, on Windows the program with its window.

## Use

```sh
caravan-services init              # write a sample caravan-services.toml
caravan-services check             # check it and show the order of the start
caravan-services                   # start everything
caravan-services --only api        # start api and what it depends on
caravan-services --gui             # the same in a window
caravan-services --choose          # a window that asks for the file first
```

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

`caravan-services --help` lists the options. The [Turkish README](README.md) describes every field and key.

## Limits

- Tried on macOS 27.3, Apple M4: all tests, the terminal screen, plain lines, the window, and two containers with OrbStack. No process stayed after Ctrl-C, `SIGTERM`, a closed terminal, a crashed service or a closed window. **Not tried** there: installing `caravan-services.app`, opening a real browser, a real Intel Mac (the Intel build was tried with Rosetta) and older versions of macOS.
- On Windows the tests run on the Windows Server 2022 machine of GitHub, where the window was also opened for some seconds and a picture of it checked. Nobody has used the program on Windows by hand yet, and Docker was not tried there. The package is not signed, so Windows warns at the first start of a copy that was downloaded with a browser.
- On Windows `cmd /c` runs the commands, which must be a single line. A service is asked to stop with Ctrl+C in a hidden console of its own; whatever is left after the timeout is ended through a job object, also when the program itself is killed. Scripts run by Git Bash and programs started with `start /b` do not notice Ctrl+C and end at the timeout. A service without a console is ended at once. `SIGUSR1` does not exist, so plain mode reads a changed config file by itself. The files of `--log-dir` get the access rules of their folder. Output is read as UTF-8.
- On Linux the earlier look of the window was tried on a virtual X11 display, today's look has not been tried there yet. Wayland and a real graphics card have not been tried either.
- If the main process of a container ignores `SIGTERM`, only the `docker` command is killed after the timeout and the container goes on. `docker run --rm --init` avoids that.
- A process that leaves its process group, for example with `setsid`, is not stopped. If the program itself is killed with `SIGKILL`, the services stay, except on Windows.
- Ready checks reach local addresses only, without HTTPS.
- Commands and environment values are never shown, but what a service prints itself is.

## License

[Apache-2.0](LICENSE). The licenses of the libraries and icons in the program are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt). Security problems: [SECURITY.md](SECURITY.md).

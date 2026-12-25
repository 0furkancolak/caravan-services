<img src="assets/logo/logo.svg" alt="" width="112">

# caravan-services

[Türkçe](README.md)

Runs the services of a project together. It reads them from a TOML file, starts them in the order of their dependencies, shows their logs in one terminal screen or in a window, and stops every process group that it started on the way out.

![The window: a map of the services above their logs](docs/ekran.png)

## Install

From source, with a current stable Rust:

```sh
cargo install --path . --locked                  # terminal only
cargo install --path . --locked --features gui   # with the window
```

Building the window on Linux needs `libxkbcommon-x11-dev`, `libwayland-dev` and `libfontconfig-dev`. Running it needs a Vulkan driver, for example `mesa-vulkan-drivers`.

`packaging/package.sh` builds an archive in `dist/`. On macOS it holds `caravan-services.app`, on Linux a menu entry in `share/`.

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

- Running it on macOS has **not been tried** yet. Only the compiler and clippy have checked that code. Windows is not supported.
- The window was tried on a virtual X11 display, not on Wayland or a real graphics card.
- A process that leaves its process group, for example with `setsid`, is not stopped. If the program itself is killed with `SIGKILL`, the services stay.
- Ready checks reach local addresses only, without HTTPS.
- Commands and environment values are never shown, but what a service prints itself is.

## License

[MIT](LICENSE). The licenses of the libraries and icons in the program are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt). Security problems: [SECURITY.md](SECURITY.md).

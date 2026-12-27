# Caravan Services: detailed reference

[Türkçe](usage.tr.md) | [Main page](../README.md)

This page has every option, the configuration file, how the program works and the full list of limits. The short introduction and the installation are on [the main page](../README.md).

## Installation details

The packages on the [Releases](https://github.com/0furkancolak/caravan-services/releases) page include the window. If you copy the content of the `share` folder of the Linux archive to `~/.local/share`, the program appears in the menu of your desktop.

The window is optional, because GPUI is a large dependency. Building from source needs a current stable Rust (tried with 1.101). On Linux, building the window needs `libxkbcommon-x11-dev`, `libwayland-dev` and `libfontconfig-dev`, and running it needs a Vulkan driver, for example `mesa-vulkan-drivers`.

## Commands and options

```sh
caravan-services                       # start the caravan-services.toml of this directory
caravan-services init                  # write a sample configuration, never over an existing file
caravan-services check                 # check the file and show the order of the start
caravan-services --only api,web        # start only these and what they depend on
caravan-services --group backend       # start only this group and what it depends on
caravan-services --log-dir logs        # also write the output to files such as logs/api.log
caravan-services --plain               # print lines instead of opening the screen
caravan-services --gui                 # open a window
caravan-services --choose              # a window that asks for the file first
```

The path of another file can be added to every command, except to `--choose`. `check` only takes `--only`, `--group` and a file. `--plain`, `--gui` and `--choose` cannot be used together.

## The terminal screen

```text
┌ Services ──┐┌ api ─────────────────────────────────────────┐
│running  db ││-- waiting for db                             │
│running  api││-- started, process 3844                      │
│running  web││dev request 1                                 │
└────────────┘└──────────────────────────────────────────────┘
 q quit  r restart  D with dependents  s stop/start  o open  R reload  ↑/↓ select
 a all logs  h history  PgUp/PgDn/←/→/End scroll
```

| Key | What it does |
| --- | --- |
| `↑` `↓` or `k` `j` | Selects a service |
| `a` | Shows the logs of all services together |
| `h` | Shows the history of events: what started, crashed and restarted |
| `r` | Restarts the selected service |
| `D` | Restarts the selected service together with everything that depends on it, directly or not |
| `o` | Opens the page of the service in the browser |
| `s` | Stops the selected service, or starts it when it is stopped |
| `R` | Reads the configuration file again |
| `PgUp` `PgDn` | Scrolls the log by a page |
| `←` `→` | Scrolls long lines sideways |
| `End` | Returns to the end of the log and follows new lines |
| `q` or `Ctrl-C` | Stops the services and quits, a second press kills them without waiting |

Without a terminal (a pipe, CI) or with `--plain`, the logs are printed line by line:

```text
db  | -- started, process 3453
api | -- waiting for db
db  | -- ready on port 15432
api | -- started, process 3457
api | dev request 1
```

When plain output goes to a terminal, the names of the services are coloured (`NO_COLOR` turns this off). `kill -USR1 <process>` makes the program read the configuration again.

## The window

`--choose` is the same as a double click on the app on macOS or on `caravan-services.exe` on Windows. Once you have chosen the file, or typed its path and pressed `Enter`, the services and the order of the start are shown. No command runs before you confirm with the "Start" button or `Ctrl-Enter` (`Cmd-Enter` on macOS).

The window lists the services in the order of the start. Each row has the state, health, port, CPU, memory, uptime and the services it needs. The row of a failed service shows the reason of the failure instead. The details of the selected service are on the right and its log is below. In a narrow window a button opens the details, which then take the place of the list. The filter takes plain text, or a regular expression between slashes such as `/GET|POST/`. The log area switches between the log of the selected service, the logs of all services and the events.

The colours follow the system, and the menu at the top right can set light or dark. This choice is not saved. The commands are also in this menu and in the menu bar of macOS.

| Key (`Cmd` instead of `Ctrl` on macOS) | What it does |
| --- | --- |
| `↑` `↓` | Selects the previous or next service of the list |
| `←` `→` | Goes to a service that the selected one needs, or to one that needs it |
| `Enter` `Ctrl-I` | Shows or hides the details |
| `Ctrl-S` | Stops the selected service, or starts it when it is stopped |
| `Ctrl-R` | Restarts the selected service |
| `Ctrl-D` | Restarts it together with its dependents |
| `Ctrl-O` | Opens the page of the service in the browser, or chooses a file while the window asks for one |
| `Ctrl-Shift-S` `Ctrl-Shift-X` | Starts or stops all services |
| `Ctrl-Shift-R` | Reads the configuration file again |
| `Ctrl-F` | Goes to the log filter |
| `Ctrl-E` | Goes to the previous line with an error |
| `Ctrl-C` | Copies the marked lines, or all shown lines when none is marked |
| `Ctrl-J` | Shows or hides the log |
| `Alt-↑` `Alt-↓` | Makes the log area larger or smaller |
| `Ctrl-Tab` (also `Ctrl` on macOS) | Goes to the next log |
| `Ctrl-T` | Switches between light and dark |
| `Esc` | Clears the filter and the marks |
| `Ctrl-Q` `Ctrl-W` | Stops the services and quits, a second press kills them without waiting |

## Configuration

```toml
[services.db]
command = "postgres -D data"
ready_port = 5432

[services.migrate]
command = "npm run migrate"
directory = "backend"
once = true
depends_on = ["db"]

[services.api]
command = "npm run dev"
directory = "backend"
env_file = ".env"
environment = { MODE = "dev" }
ready_http = "http://127.0.0.1:3000/health"
health_interval_secs = 10
restart = "on-failure"
watch = ["src"]
groups = ["backend"]
depends_on = ["migrate"]
```

| Field | Meaning | Default |
| --- | --- | --- |
| `command` | Command that runs with `/bin/sh -c`, on Windows with `cmd /c`. On Windows it must be a single line | required |
| `directory` | Working directory, relative to the directory of the TOML file | directory of the TOML file |
| `environment` | Variables added to the current environment, with values as quoted text | empty |
| `env_file` | File with `NAME=value` lines, relative to the directory of the TOML file. If a name is also in `environment`, that one counts | none |
| `depends_on` | Services that must be ready first | empty |
| `ready_port` | Local TCP port. The service counts as ready when it accepts connections. Different for each service | none |
| `ready_http` | Local `http://` address. The service counts as ready when it answers with 2xx or 3xx | none |
| `once` | With `true` the service is a job that runs once and ends, and its dependents wait until it ends without an error | `false` |
| `ready_timeout_secs` | Time allowed to become ready (1-3600), not used for `once` jobs | 30 |
| `restart` | With `"on-failure"` a failed service is started again by itself | `"never"` |
| `health_interval_secs` | Repeats the check of `ready_port` or `ready_http` at this interval once the service is ready (1-3600) | not repeated |
| `watch` | Files and directories that restart the service when they change, relative to its working directory | empty |
| `groups` | Names of groups for `--group` | empty |
| `url` | Local `http://` address that opens in the browser | front page of the server in `ready_http` |
| `stop_timeout_secs` | Time between the request to stop and killing (1-3600) | 5 |

## How it works

- **Order:** A service starts when its dependencies are ready. Only one of `ready_port`, `ready_http` and `once` can be used. Without any of them, a service counts as ready as soon as it starts. If there is a cycle, nothing starts and the cycle is shown: `dependency cycle: a -> b -> a`. The log of a waiting service says what it waits for: `waiting for db`.
- **Processes:** Each service runs in its own process group. To stop it, the group gets `SIGTERM`, and `SIGKILL` when the time is up. On Windows each service runs in a job object with a hidden console of its own: that console gets `Ctrl+C`, and when the time is up every process in the object is ended. Dependents stop before the services they depend on. If the main process ends by itself, the child processes it left behind are stopped too.
- **Leaving:** The same shutdown happens with `q`, `Ctrl-C`, `SIGTERM`, `SIGHUP` and `SIGQUIT`, when the terminal window closes, and after an error. On Windows `Ctrl-Break` does the same.
- **Trying again:** With `restart = "on-failure"` the pause grows from 1 to 2, 4, 8 and 16 seconds and stays at 30 seconds. After 10 attempts the service counts as failed. The counter starts over for a service that stays up for 60 seconds. A service that you stopped by hand does not start by itself.
- **Health:** When the repeated check fails 3 times in a row, the service becomes `degraded`. With `restart = "on-failure"` it is restarted. Without it, the service returns to `running` by itself when it answers again.
- **Watching files:** Names, sizes and modification times of the watched files are checked every half second. The service restarts once, after half a second without further changes. Hidden files and the directories `target`, `node_modules` and `__pycache__` are skipped.
- **Restarting with dependents:** The dependents stop first, then the service itself, and then all of them start in the order of the start. The chain also goes through finished `once` jobs, and **these jobs run again**, because their work may have been lost with the old service, for example the tables of a temporary database. So `once` commands should be safe to repeat. If one is not, `r` restarts the service alone. Failed dependents are tried again too, and services that you stopped by hand are not started.
- **Preparation command:** There is no separate "run first" field. A service with `once = true` does the same, with its own log, state and time limit, and several services can wait for it.
- **Busy port:** If another program holds the port, its name and process number are shown: `port 5432 is already in use by postgres (process 812)`.
- **Resource use:** CPU and memory are added up every two seconds for the whole process group of a service. 100% is one full core.
- **Reading the file again:** Unchanged services keep running, changed ones restart, removed ones stop and new ones start. If the file has an error, the reason is shown and the old settings stay in use.
- **Window:** The services are run by a separate thread, so drawing never holds them up. The window stays open until every service has stopped. The close button, keys, signals, forced closing of the window and the death of the display server are tested on Linux, signals and the exit code on macOS too.
- **Missing program:** If a program in the command is not found (exit code 127), this is stated plainly. An app opened from Finder does not know the `PATH` of your terminal, so programs such as `npm` may not be found. You can set `PATH` in `environment`, or start the program from the terminal.
- **Failure:** On the screen, the other services go on when one fails, and `r` restarts it. In plain output the first failure stops all services.
- **Exit code:** 0 after success and when you quit (also when a reader such as `| head` closes), 1 after an error in the configuration or a service, 2 for a wrong argument. The code is also 1 when you leave the screen while a service is in a failed state.
- **Logs:** The last 2000 lines of each service are kept in memory, and lines longer than 4096 bytes are split. If the program cannot keep up, the service waits while it writes, and memory does not grow. A file of `--log-dir` is renamed to `api.log.1` at 5 MiB, so each service takes at most 10 MiB. Only you can read the files. On Windows they get the access rights of their directory, so it is best to keep that directory inside your user profile.

## Limits

- The configuration file is not watched. Changes are read with `R`, with the button in the window, or with `SIGUSR1` in plain output. Windows has no such signal, so plain output reads a changed file by itself there. A changed `env_file` is read in the same way, but without a notice. If the file has changed, `r` runs the service with the old settings and says so in its log.
- **Tried on macOS** (macOS 27.3, Apple M4): all tests, `init`, `check`, `--only`, plain output and the terminal screen. `ps` confirmed that no child process stayed after `Ctrl-C`, `SIGTERM`, a closed terminal, a crashed service and a closed window. The owner of a busy port (`lsof`), CPU and memory (`ps`) and two containers with OrbStack were tried. In the window: light and dark colours, a Retina display, a small size, the file dialog, the menu bar and the `Cmd` shortcuts.
- **Not tried on macOS:** installing `Caravan Services.app` and opening it from Finder, opening a real browser, a real Intel Mac (the Intel half of the package was only started with Rosetta) and older versions of macOS. Opening with a double click was tried on Linux with the same folder structure and a short `PATH`.
- If the main process of a container started with `docker run` ignores `SIGTERM`, only the `docker` command is killed when the time is up, and the container goes on. `docker run --rm --init` helps, and so does a larger `stop_timeout_secs` for containers that stop slowly.
- The earlier look of the window was tried on Linux on a virtual X11 display (Xvfb), drawn in software. Today's look has not been tried there yet, and neither have Wayland and a real graphics card.
- **Windows:** The tests run on GitHub's Windows Server 2022 machine, where the window was also opened for a few seconds, drawn in software, and a picture of it checked. Nobody has used the program on Windows by hand yet, and it was not tried with Docker there. The package is not signed, so Windows warns at the first start of a copy that was downloaded with a browser.
- On Windows, a service that ignores `Ctrl+C` is ended when the time is up (this includes scripts run by Git Bash), and a service without a console is ended at once. The output is taken as UTF-8, so programs that write in an old code page may show wrong letters. `cmd` replaces `%NAME%` in a command with the value of the variable, and treats characters such as `&` inside it as commands.
- On Windows, everything a service starts ends with it. This includes a browser that a development server opens by itself, with all its tabs, so it is safer to switch that option off in the server. The browser that Caravan Services opens is not affected.
- Closing the console window on Windows leaves about five seconds before the system ends the program. Services that have not stopped by then are ended without being asked. `q` and `Ctrl+C` stop them in order.
- If the program itself is killed with `SIGKILL`, it cannot shut down and the services stay behind. On Windows the services end with it.
- Processes that leave the process group, for example with `setsid`, are neither followed nor stopped. Services have to run in the foreground. A command that puts itself into the background counts as finished.
- In containers whose init does not collect orphaned processes, dead child processes look alive. Stopping then takes longer and may report an error.
- Stopping, and restarting with `r`, affect only the selected service. Services that depend on it go on.
- Ready checks reach local addresses only, and HTTPS is not supported.
- The standard input of services is closed, so commands that wait for the keyboard do not work.
- Colours are removed from logs, and a line appears only when it is complete. Programs that buffer their output without a terminal may show their logs late.
- Secrets that a service prints itself are not hidden. The program never shows environment variables or commands, and errors in the configuration name only the line and the field, not the values.
- Memory is the sum of the processes, so shared memory is counted more than once. On macOS compressed memory is not counted, so the value can look too small when memory is short. The owner of a busy port cannot be shown when the process belongs to another user.
- `watch` follows at most 10,000 files. Beyond that it says so and stops watching. A service that writes into its own watched directory restarts over and over.
- `--choose` does not remember the last file. On Linux the "Choose a file" button needs xdg-desktop-portal, and without it the path is typed. The file dialog itself was not tried on Linux.
- Opening the browser needs `xdg-open` on Linux. No real browser was opened in the tests or trials.
- The log filter, the jump to an error and copying are only in the window. An error line is one that contains a word such as `error`, `failed` or `panic`.
- The history keeps the last 2000 events and is gone when the program ends.
- At most 64 services and a configuration file of 1 MiB are accepted.

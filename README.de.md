<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="Logo von Caravan Services">

<h1>Caravan Services</h1>

Startet die Dienste Ihres Projekts aus einer Datei in der richtigen Reihenfolge, zeigt ihre Logs zusammen und beendet beim Schließen alles.

[Website (Englisch)](https://caravan-services.nafru.com/en/) | [Download](https://github.com/0furkancolak/caravan-services/releases/latest) | [Sponsor](https://github.com/sponsors/nafrucom)

[English](README.md) | [Türkçe](README.tr.md) | Deutsch

[![Neueste Version](https://img.shields.io/github/v/release/0furkancolak/caravan-services?label=Version)](https://github.com/0furkancolak/caravan-services/releases/latest)
[![Status der CI](https://github.com/0furkancolak/caravan-services/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/caravan-services/actions/workflows/ci.yml)
[![Lizenz: Apache-2.0](https://img.shields.io/badge/Lizenz-Apache--2.0-blue)](LICENSE)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/ekran-koyu.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/ekran.png">
  <img src="docs/ekran.png" alt="Das Fenster von Caravan Services: neun Dienste mit Zustand, Prüfung, Port, CPU und Speicher, rechts die Details des Dienstes api, darunter sein Log">
</picture>

## Vier Terminals und die richtige Reihenfolge

Erst die Datenbank, dann die Migration, dann die API, dann das Frontend. Startet eines zu früh, scheitert die Verbindung. Abends schließen Sie alles einzeln, und was Sie vergessen, belegt am nächsten Morgen noch seinen Port.

Caravan Services liest die Reihenfolge aus einer Datei, wartet, bis jeder Dienst wirklich bereit ist, und zeigt die Logs auf einem Bildschirm. Beim Beenden stoppt es alles, was es gestartet hat, auch die Kindprozesse. Die Befehle laufen direkt auf Ihrem Rechner, ohne Images. Wenn Sie Isolation brauchen, passt Docker Compose besser.

## Funktionen

- **Wartet, bis ein Dienst bereit ist.** Ein Port öffnet sich, eine lokale Adresse antwortet, oder ein einmaliger Auftrag wie eine Migration endet.
- **Startet neu, wenn es nötig ist.** Nach einem Fehler, nach Änderungen an beobachteten Dateien oder zusammen mit allem, was davon abhängt.
- **Startet auch nur einen Teil.** `--only api` startet `api` und was es braucht, `--group` macht dasselbe für eine Gruppe.
- **Nennt, wer einen Port belegt.** `port 5432 is already in use by postgres (process 812)`.
- **Zeigt, was jeder Dienst verbraucht.** Zustand, Prüfung, Port, Laufzeit sowie CPU und Speicher samt Kindprozessen.
- **Liest neue Einstellungen ohne Stopp.** Unveränderte Dienste laufen weiter.
- **Drei Ansichten.** Ein Terminalbildschirm, einfache Zeilen für Pipes und CI und ein Fenster mit Log-Filter.
- **Bewahrt Logs auf, wenn Sie möchten.** `--log-dir logs` schreibt zusätzlich eine Datei pro Dienst.

## Installation

Alle Pakete enthalten das Fenster.

### macOS

Mit [Homebrew](https://brew.sh). Das Mac-Paket läuft auf Apple Silicon und Intel.

```sh
brew install --cask 0furkancolak/tap/caravan-services
```

### Windows

Mit [Scoop](https://scoop.sh):

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install caravan-services
```

### Installationsdateien

Auf [der Seite der neuesten Version](https://github.com/0furkancolak/caravan-services/releases/latest) liegen `.dmg` für den Mac, `-setup.exe` für Windows, `.deb` für Debian und Ubuntu und ein `.tar.gz` für andere Linux-Systeme. Das Mac-Paket ist signiert und von Apple freigegeben. Die Windows-Datei ist nicht signiert, deshalb warnt Windows beim Öffnen.

### Aus dem Quellcode

Mit einem aktuellen stabilen Rust (getestet mit 1.101):

```sh
git clone https://github.com/0furkancolak/caravan-services
cd caravan-services
cargo install --path . --locked                  # nur Terminal
cargo install --path . --locked --features gui   # mit Fenster
```

Die Pakete, die Linux für das Fenster braucht, stehen in [der englischen Referenz](docs/usage.md#installation-details).

## Schnellstart

Beschreiben Sie Ihre Dienste in `caravan-services.toml`:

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
caravan-services init         # schreibt eine Beispieldatei, nie über eine vorhandene
caravan-services check        # prüft die Datei und zeigt die Startreihenfolge
caravan-services              # startet alles
caravan-services --only api   # startet api und was es braucht
caravan-services --gui        # dasselbe im Fenster
```

Im Terminalbildschirm startet `r` den gewählten Dienst neu, `s` stoppt oder startet ihn, `a` zeigt alle Logs zusammen, `R` liest die Datei neu, und `q` beendet alles. Das Fenster bietet dieselben Aktionen als Knöpfe und Tasten. Per Doppelklick geöffnet, fragt die App zuerst nach der Datei, und vor dem Klick auf "Start" läuft kein Befehl.

## Grenzen

- **Was ein Dienst ausgibt, erscheint unverändert, auch Geheimnisse.** Das Programm selbst zeigt weder Befehle noch Umgebungswerte.
- Wird das Programm mit `SIGKILL` beendet, laufen die Dienste weiter, außer unter Windows. Ein Prozess, der seine Prozessgruppe verlässt, etwa mit `setsid`, wird nicht gestoppt.
- `once`-Aufträge laufen erneut, wenn ein Dienst, von dem sie abhängen, samt seinen Abhängigen neu startet. Sie sollten also wiederholbar sein.
- Ein Container, der `SIGTERM` ignoriert, kann weiterlaufen, nachdem `docker run` beendet wurde. `docker run --rm --init` hilft.
- Die Prüfung der Bereitschaft erreicht nur lokale Adressen, ohne HTTPS.
- Getestet unter macOS 27.3 auf einem Apple M4. Die Installation der gepackten App, das Öffnen eines echten Browsers, ein echter Intel-Mac und ältere macOS-Versionen wurden nicht getestet.
- **Unter Windows hat es noch niemand von Hand benutzt**, auch Docker wurde dort nicht getestet. Befehle müssen unter Windows in einer Zeile stehen.
- Unter Windows endet ein Browser, den ein Dienst selbst öffnet, zusammen mit diesem Dienst. Wird das Konsolenfenster geschlossen, bleiben etwa fünf Sekunden zum Stoppen, mit `q` und `Ctrl+C` gibt es diese Grenze nicht.
- Das heutige Aussehen des Fensters wurde unter Linux noch nicht getestet, ebenso wenig Wayland und eine echte Grafikkarte.

[Alle Grenzen](docs/usage.md#limits) (auf Englisch)

## Dokumentation

- [Ausführliche Referenz](docs/usage.md) (auf Englisch): alle Felder der Datei, alle Tasten, Exit-Codes, die Arbeitsweise und alle Grenzen
- [Änderungen](CHANGELOG.md) (auf Englisch)

## Mitmachen

Fehler und Ideen sind in [den Issues](https://github.com/0furkancolak/caravan-services/issues) willkommen. `cargo test` führt die Tests aus. Sicherheitsprobleme gehören nicht in ein öffentliches Issue. [SECURITY.md](SECURITY.md) beschreibt die private Meldung.

## Unterstützung

Wenn Ihnen Caravan Services nützt, können Sie das Projekt über [GitHub Sponsors](https://github.com/sponsors/nafrucom) unterstützen. Alle Funktionen bleiben in jedem Fall kostenlos. Für alles andere gibt es [die Kontaktseite von Nafru](https://nafru.com/de/kontakt).

## Lizenz

[Apache-2.0](LICENSE). Die Lizenzen der enthaltenen Software stehen in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).

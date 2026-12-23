<div align="center">

# 🎮 PRVDS Game Launcher

**Alle deine Spiele an einem Ort. Und ein aufgeräumter Desktop.**

Ein schneller, schlanker Game Launcher für Windows 10/11, gebaut mit Rust und Tauri.
Er holt Spiele aus Steam, Epic, Ubisoft Connect, EA App, Battle.net und Riot in einen gemeinsamen „Game Space“,
räumt die Verknüpfungen vom Desktop und misst nebenbei deine Spielzeit.

[![CI](https://github.com/Provadis/PRVDS-Game-Launcher/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Provadis/PRVDS-Game-Launcher/actions/workflows/ci.yml)
[![Windows installer](https://github.com/Provadis/PRVDS-Game-Launcher/actions/workflows/release.yml/badge.svg?branch=dev)](https://github.com/Provadis/PRVDS-Game-Launcher/actions/workflows/release.yml)
[![Version](https://img.shields.io/github/package-json/v/Provadis/PRVDS-Game-Launcher/dev?label=version&color=8b9cff)](package.json)
[![Dev-Build](https://img.shields.io/badge/dev--build-herunterladen-f0883e?logo=github)](https://github.com/Provadis/PRVDS-Game-Launcher/releases/tag/dev-latest)
[![Lizenz](https://img.shields.io/github/license/Provadis/PRVDS-Game-Launcher?label=lizenz&color=3fb950)](LICENSE)
[![Letzter Commit](https://img.shields.io/github/last-commit/Provadis/PRVDS-Game-Launcher/dev?label=letzter%20commit)](https://github.com/Provadis/PRVDS-Game-Launcher/commits/dev)

![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-stable-000000?logo=rust)
![Tauri](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white)
![Svelte](https://img.shields.io/badge/Svelte-5-FF3E00?logo=svelte&logoColor=white)
![TypeScript](https://img.shields.io/badge/TypeScript-3178C6?logo=typescript&logoColor=white)
![SQLite](https://img.shields.io/badge/SQLite-003B57?logo=sqlite&logoColor=white)
![Sprachen](https://img.shields.io/badge/Sprachen-Deutsch%20%7C%20English-555)

[Funktionen](#-funktionen) · [Screenshots](#-screenshots) · [Installation](#-installation) ·
[Tastenkürzel](#%EF%B8%8F-tastenkürzel) · [Cover](#%EF%B8%8F-cover-und-infos) · [Privatsphäre](#-daten-und-privatsphäre) ·
[Entwicklung](#%EF%B8%8F-entwicklung)

<br>

![Bibliothek](docs/screenshots/library.webp)

</div>

> [!WARNING]
> **Spaßprojekt, mit KI gebaut.** Dieser Launcher ist ein privates Hobbyprojekt. Große Teile des Codes wurden
> mit einer KI (Claude von Anthropic) geschrieben und von Menschen geprüft und getestet, aber nicht wie ein
> kommerzielles Produkt. Es gibt **keine Garantie und keinen Support**. Die Nutzung erfolgt **auf eigene „Gefahr“**.
> Die App verschiebt Dateien auf deinem Desktop. Dabei achtet sie auf Sicherheit (Kopie prüfen, Journal,
> Rückgängig), trotzdem gilt: Wer wichtige Verknüpfungen hat, legt vorher eine Sicherung an.
> Siehe auch die [Lizenz](LICENSE).

## ✨ Funktionen

| | |
|---|---|
| 🧹 **Desktop aufräumen** | Liest die Verknüpfungen (`.lnk`, `.url`) vom eigenen und vom öffentlichen Desktop, erkennt die Spiele darunter und verschiebt sie in den App-Ordner. Jeder Schritt lässt sich rückgängig machen, auch an die alte Position auf dem Desktop. |
| 🔌 **Launcher einlesen** | Findet alle installierten Spiele in Steam, Epic, Ubisoft Connect, EA App, Battle.net und Riot, ganz ohne Desktop-Verknüpfung. Beim Start prüft die App, was neu dazugekommen oder deinstalliert ist. Deinstallierte Spiele bleiben mit ihrer Spielzeit erhalten. |
| 📂 **Eigene Spiele-Ordner** | Weitere Orte in den Einstellungen eintragen, zum Beispiel eine zweite Festplatte. Der Dienst (Steam, Epic, Ubisoft, EA, Battle.net, Riot) wird erkannt und lässt sich pro Ordner und pro Spiel ändern. Spiele ohne Launcher starten direkt über ihre `.exe`. |
| 🗂️ **Game Space** | Cover-Grid oder Liste, Suche, Sortierung (Name, zuletzt gespielt, Spielzeit, hinzugefügt …), Filter nach Plattform, Genre, Tags, Status und Spielzeitraum. „Weiterspielen“ zeigt oben das zuletzt gespielte Spiel. |
| 🧩 **Boards** | Eigene Startseiten zum Selbst-Anordnen: Felder mit Titel, Spiele per Drag & Drop auf Plätze, Lücken inklusive. Felder können eine Sammlung automatisch zeigen, sich farblich an ihre Cover anpassen und horizontal scrollen. Beim Größerziehen rasten sie auf gleicher Höhe mit ihren Nachbarn ein, beim Verschieben an Hilfslinien. Mehrere Felder lassen sich zusammen ausrichten und gleichmäßig verteilen. Ein Board lässt sich als Startseite festlegen. |
| 🌌 **Hintergründe** | Jedes Board kann einen Hintergrund haben: eingebaute, teils animierte Szenen (Aurora, Synthwave, Ozean …) oder ein eigenes Bild oder Video, mit Ausrichtung und Abdunkeln. |
| ⚡ **Schnellstart** | <kbd>Strg</kbd> + <kbd>K</kbd> öffnet eine Suche wie Spotlight. Ein paar Buchstaben oder Kürzel wie `bg3` tippen, <kbd>Enter</kbd> drücken, Spiel läuft. |
| 🔖 **Bookmarks** | Guides, Karten oder Programme pro Spiel hinterlegen. Auf Wunsch öffnen sie sich zuerst, 5 Sekunden später startet das Spiel. |
| ⏱️ **Spielzeit** | Erkennt, wann ein Spiel läuft, auch wenn es über Steam, eine Verknüpfung oder schon vor der App gestartet wurde. Zeigt Sitzungen und einen 30-Tage-Verlauf. |
| ✨ **Lebendige Cover** | Cover neigen sich zur Maus, mit Lichtreflex, Name und Spielzeit. Bei „Animationen reduzieren“ in Windows bleiben sie ruhig. |
| 🌌 **Hintergrund folgt dem Spiel** | Auf einem Board zeigt der Hintergrund das Bild des Spiels unter der Maus. Pro Board abschaltbar im Menü „Hintergrund“. |
| 🎨 **Themen** | Sechs abgestimmte Farbthemen, eine eigene Akzentfarbe oder automatisch die Farbe vom Cover. |
| 🎨 **Stil pro Feld** | Milchglas, ohne Kasten oder mit farbigem Rand aus den Covern: Jedes Feld auf einem Board sieht aus, wie du willst. |
| 🖼️ **Cover und Infos** | Offizielle Store-Bilder von Steam und Epic, dazu optional IGDB und SteamGridDB. Eigene Bilder gehen per Klick oder Drag & Drop. |
| 📁 **Sammlungen und Ansichten** | Sammlungen per Drag & Drop, gespeicherte Ansichten mit Filter, Sortierung und Layout. |
| 🌍 **Deutsch und Englisch** | Umschaltbar in den Einstellungen. Beim ersten Start gilt die Windows-Sprache. |
| 🎨 **Stil pro Feld** | Milchglas, ohne Kasten oder mit farbigem Rand aus den Covern: Jedes Feld auf einem Board sieht aus, wie du willst. |
| 🖼️ **Kachelgrößen auf Boards** | Lieblingsspiele stehen groß oder als Banner auf dem Board, mit Name und Spielzeit. Was im Weg steht, rückt zur Seite. |
| 🔄 **Switcher auf Boards** | Mehrere Spiele in einer Kachel, die von selbst durchwechselt. Oder als Laufband mit mehreren Covern, horizontal oder vertikal und an der Ecke auf jede Länge gezogen. Das gezeigte Spiel startest du direkt, und auflösen lässt sich der Switcher jederzeit. |
| 🎲 **Was spiele ich heute?** | Die Bühne auf „Alle Spiele“ schlägt jeden Tag andere Spiele vor. Wer sich nicht entscheiden kann, lässt das Los entscheiden. |
| 💽 **Speicherplatz** | Zeigt, wie viel Platz jedes Spiel belegt und wie voll die Laufwerke sind. Große, lange nicht gespielte Spiele fallen sofort auf. |
| ☑️ **Mehrere Spiele bearbeiten** | Mit Strg+Klick, Umschalt+Klick oder „Auswählen“ markieren und zusammen taggen, in Sammlungen legen, verstecken oder den Status setzen, mit „Rückgängig“. |
| 📝 **Status und Notizen** | „Will ich spielen“, „Spiele ich gerade“, „Durchgespielt“ oder „Abgebrochen“, dazu Notizen, die auch die Suche findet. Board-Felder können sich nach Status selbst füllen. |
| 📌 **Tray** | Läuft nach dem Schließen neben der Uhr weiter und zählt die Spielzeit, auf Wunsch startet er mit Windows. |
| 💾 **Sicherungen** | Sichert die Bibliothek einmal am Tag und vor jedem Datenbank-Umbau, mit „Wiederherstellen“ in den Einstellungen. |
| 🔄 **Updates** | Sucht auf Wunsch beim Start nach neuen Versionen, mit den Kanälen „Stabil“ und „Dev“. Alle Updates sind signiert. |

## 📸 Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/board.webp" alt="Board mit Synthwave-Hintergrund"><br><sub><b>Boards</b> mit animiertem Hintergrund</sub></td>
    <td width="50%"><img src="docs/screenshots/boardedit.webp" alt="Board bearbeiten"><br><sub><b>Board bearbeiten</b>: Felder ziehen, Spiele einsortieren, Hintergrund wählen</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/quick.webp" alt="Schnellstart"><br><sub><b>Schnellstart</b> mit <kbd>Strg</kbd> + <kbd>K</kbd></sub></td>
    <td width="50%"><img src="docs/screenshots/detail.webp" alt="Spieldetails"><br><sub><b>Spieldetails</b> mit Spielzeitverlauf</sub></td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/screenshots/import.png" alt="Import-Assistent"><br><sub><b>Import-Assistent</b> für den Desktop</sub></td>
  </tr>
</table>

## 📦 Installation

1. Den neuesten Installer `PRVDS-Game-Launcher_<Version>_x64-setup.exe` unter
   [Releases](https://github.com/Provadis/PRVDS-Game-Launcher/releases) herunterladen.
2. Installieren. Admin-Rechte sind nicht nötig, die App wird nur für den eigenen Windows-Benutzer installiert.
3. Beim ersten Start „Desktop einlesen“ oder „Aus Launchern einlesen“ wählen, Spiele auswählen, fertig.

> [!TIP]
> Wer neue Funktionen früher haben möchte, nimmt den Pre-Release
> [`dev-latest`](https://github.com/Provadis/PRVDS-Game-Launcher/releases/tag/dev-latest) oder stellt in den
> Einstellungen den Update-Kanal auf „Dev“. Dev-Builds können Fehler enthalten.

### Unterstützte Launcher

| Launcher | Desktop-Import | Direkt einlesen | Start über | Offizielle Cover |
|---|:---:|:---:|---|---|
| Steam | ✅ | ✅ | Steam | Steam |
| Epic Games | ✅ | ✅ | Epic Launcher | Epic (aus dem installierten Launcher) |
| Ubisoft Connect | ✅ | ✅ | Ubisoft Connect | Steam, falls dort vorhanden, sonst IGDB |
| EA App | ✅ | ✅ | EA App | Steam, falls dort vorhanden, sonst IGDB |
| Battle.net | ✅ | ✅ | Battle.net | Steam, falls dort vorhanden, sonst IGDB |
| Riot Games | ✅ | ✅ | Riot Client | IGDB |
| Sonstige (`.exe`, `.lnk`, `.url`) | ✅ | über Spiele-Ordner | direkt | IGDB, SteamGridDB |

## ⌨️ Tastenkürzel

| Kürzel | Aktion |
|---|---|
| <kbd>Strg</kbd> + <kbd>K</kbd> | Schnellstart öffnen oder schließen |
| <kbd>↑</kbd> <kbd>↓</kbd> | Im Schnellstart ein Spiel auswählen |
| <kbd>Enter</kbd> | Ausgewähltes Spiel starten |
| <kbd>Strg</kbd> + <kbd>Enter</kbd> | Details des ausgewählten Spiels öffnen |
| <kbd>Strg</kbd> + Klick | Spiel in der Bibliothek markieren |
| <kbd>Umschalt</kbd> + Klick | Alle Spiele dazwischen markieren |
| <kbd>Strg</kbd> + <kbd>A</kbd> | Alle sichtbaren Spiele markieren |
| <kbd>Strg</kbd> + <kbd>Z</kbd> | Beim Bearbeiten eines Boards die letzte Aktion rückgängig machen |
| <kbd>Esc</kbd> | Auswahl aufheben, Schnellstart, Dialog oder Board-Bearbeitung schließen |

## 🖼️ Cover und Infos

Die App sucht in dieser Reihenfolge und nimmt den ersten Treffer:

1. **Steam:** offizielle Library-Bilder für Steam-Spiele und für Spiele anderer Launcher, die es auch auf Steam gibt.
2. **Epic:** offizielle Store-Bilder aus dem Katalog des installierten Epic Launchers.
3. **IGDB:** offizielle Box-Art samt Genre, Entwickler und Erscheinungsjahr, nur mit eigenem Key.
4. **SteamGridDB:** Community-Bilder als Rückfall, nur mit eigenem Key.

Eigene Bilder: In den Spieldetails auf das Cover klicken und „Eigenes Bild“ wählen, oder eine Bilddatei direkt
auf das Cover ziehen. Das Bild wird in den Datenordner kopiert und auf Cover-Größe gebracht.

**Neue Cover:** Einmal am Tag prüft die App im Hintergrund, ob ein Store ein neues Cover oder Hintergrundbild hat, und
übernimmt es. Selbst gewählte und wiederhergestellte Bilder bleiben, bis du in der Bildauswahl „Automatisch
aktualisieren“ einschaltest. Bilder von SteamGridDB werden nur durch bessere Quellen ersetzt. Epic-Bilder ändern sich
erst, wenn der Epic Launcher seinen Katalog aktualisiert hat. Abschalten lässt sich die Prüfung in den Einstellungen.

**Frühere Cover:** Ersetzte Bilder bleiben erhalten, je Spiel die letzten 10 Cover und 10 Hintergrundbilder. In der
Bildauswahl stehen sie mit Quelle und Datum unter „Frühere Bilder“, ein Klick stellt sie wieder her.

<details>
<summary><b>IGDB-Key einrichten</b> (kostenlos, ca. 5 Minuten)</summary>

1. Auf [dev.twitch.tv/console](https://dev.twitch.tv/console) mit einem Twitch-Konto anmelden. Dafür muss die
   Zwei-Faktor-Anmeldung an sein.
2. „Register Your Application“ wählen. Der Name ist egal, als OAuth Redirect `http://localhost`, als Kategorie
   „Application Integration“ und als Client-Typ „Confidential“.
3. Client-ID kopieren und mit „New Secret“ ein Client-Secret erzeugen.
4. Beides im Launcher unter Einstellungen bei „Cover und Metadaten“ eintragen, speichern und
   „Alle Cover neu laden“ drücken.

</details>

## 🔒 Daten und Privatsphäre

- Alle Daten bleiben lokal unter `%APPDATA%\PRVDS\GameLauncher`: Datenbank, verschobene Verknüpfungen,
  Import-Journal, Cover und eigene Hintergründe.
- Sicherungen der Datenbank liegen im Unterordner `backups`: die letzten 7 täglichen, je 3 vor Updates und vor dem
  Wiederherstellen und 10 von Hand angelegte. Cover und eigene Hintergründe sind nicht dabei.
- Ein Log für die Fehlersuche liegt unter `logs`. Es wird höchstens 3 MB groß, gebündelt geschrieben und nirgendwohin
  gesendet. API-Keys und der Windows-Benutzername stehen nicht darin.
- Die Launcher werden nur gelesen (Installationsdaten, Registry). Die App ändert dort nichts und meldet sich nirgends an.
- API-Keys für SteamGridDB und IGDB landen in der Windows-Anmeldeinformationsverwaltung, nie in Dateien.
- Die App ruft nur diese Dienste auf: Steam (Cover und Infos), SteamGridDB und IGDB (nur mit eigenem Key)
  sowie GitHub Releases (Update-Prüfung, lässt sich abschalten). Es gibt **keine Telemetrie**.
- Auf dem öffentlichen Desktop (`C:\Users\Public\Desktop`) darf Windows ohne Admin-Rechte nichts löschen.
  Verknüpfungen von dort werden deshalb kopiert, und das Original bleibt liegen.

## 🛠️ Entwicklung

Voraussetzungen: Rust (stable), Node.js 22, unter Windows WebView2 (ist bei Windows 10/11 dabei).

```bash
npm install
npm run tauri dev           # App im Entwicklungsmodus
cargo test -p launcher-core # Tests der Kernlogik
npm run check               # Typprüfung der Oberfläche
npm run tauri build         # Installer unter target/release/bundle
```

Lokale Builds haben keinen Update-Schlüssel, deshalb ist die Update-Funktion dort ausgeschaltet.

### Aufbau

| Ordner | Inhalt |
|---|---|
| `crates/launcher-core` | Kernlogik ohne GUI: Desktop-Scan, sicheres Verschieben, Launcher-Anbindung, SQLite-Bibliothek, Filter und Sortierung, Boards, Cover und Metadaten, Spielzeit |
| `src-tauri` | Tauri-App: Commands, App-Zustand, Prozessüberwachung, Updates |
| `src` | Oberfläche (SvelteKit, Svelte 5, TypeScript), Übersetzungen in `src/lib/i18n-en.ts` |
| `docs` | Plan und Screenshots |

### Branches und Beiträge

Git Flow: Entwickelt wird auf `dev`, Releases gehen über `main`. Beide Branches sind geschützt und nehmen
Änderungen nur per Pull Request mit grüner CI an. Pull Requests gehen nach `dev`. Nach `main` lässt die CI nur
`dev`, `release/*` und `hotfix/*` durch. Issues und Pull Requests sind willkommen. Da es ein
Hobbyprojekt ist, kann eine Antwort aber dauern.

### Versionen und Builds

Die Version steht nur in `package.json`. `node scripts/version.mjs set 0.6.0` überträgt sie in `Cargo.toml`,
und die CI prüft, dass beide übereinstimmen. Bis zur ersten stabilen Version zählen wir `0.x` hoch.

| Build | Auslöser | Datei | Veröffentlicht als |
| --- | --- | --- | --- |
| Dev | jeder Push auf `dev`, außer reine Doku-Änderungen | `PRVDS-Game-Launcher_0.5.0-dev.<Build-Nr.>_x64-setup.exe` | Pre-Release `dev-latest` (Kanal „Dev“) |
| Release | Tag `v0.5.0` auf `main` | `PRVDS-Game-Launcher_0.5.0_x64-setup.exe` und `.msi` | Release `v0.5.0` (Kanal „Stabil“) |

Veröffentlicht wird erst, wenn auch die Tests grün sind. Der Installer-Workflow signiert die Update-Pakete. Dafür braucht das Repository das Secret
`TAURI_SIGNING_PRIVATE_KEY` (plus `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) und die Variable `TAURI_UPDATER_PUBKEY`.
Ohne sie entstehen weiterhin Installer als Artefakt, aber kein Release.

So entsteht ein stabiles Release:

1. `dev` per Pull Request nach `main` mergen.
2. Auf `main` den Tag setzen, der zur Version in `package.json` passt, zum Beispiel `v0.5.0`. Tags auf Commits,
   die nicht auf `main` liegen, lehnt der Workflow ab.
3. Danach auf `dev` gleich die nächste Version setzen, zum Beispiel mit `node scripts/version.mjs set 0.6.0`.
   Bis dahin schlägt die CI für `dev` fehl, denn `0.5.0-dev.30` gilt als älter als `0.5.0` und käme nie als Update an.

## 📄 Lizenz

[MIT](LICENSE). Die Test-Verknüpfungen unter `crates/launcher-core/tests/fixtures` stammen aus
[lnk-rs](https://github.com/lilopkins/lnk-rs) (MIT).

<div align="center">
<sub>Gebaut mit 🦀 Rust, ⚡ Tauri und viel ☕.</sub>
</div>

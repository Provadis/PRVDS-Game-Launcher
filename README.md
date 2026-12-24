<div align="center">

# 🎮 PRVDS Game Launcher

**Alle deine Spiele an einem Ort. Und ein aufgeräumter Desktop.**

Ein schneller, schlanker Game Launcher für Windows 10/11, gebaut mit Rust und Tauri.
Er holt Spiele aus Steam, Epic, Ubisoft Connect, EA App, Battle.net und Riot in einen gemeinsamen „Game Space“,
räumt die Verknüpfungen vom Desktop, misst nebenbei deine Spielzeit und lässt dich Startseiten bauen, die nach dir aussehen.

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
[Boards](#-boards) · [Tastenkürzel](#%EF%B8%8F-tastenkürzel) · [Cover](#%EF%B8%8F-cover-und-infos) ·
[Privatsphäre](#-daten-und-privatsphäre) · [Fragen](#-häufige-fragen) · [Entwicklung](#%EF%B8%8F-entwicklung)

<br>

![Ein Board mit großen Kacheln, Banner und Laufbändern](docs/screenshots/board.webp)

</div>

> [!WARNING]
> **Spaßprojekt, mit KI gebaut.** Dieser Launcher ist ein privates Hobbyprojekt. Große Teile des Codes wurden
> mit einer KI (Claude von Anthropic) geschrieben und von Menschen geprüft und getestet, aber nicht wie ein
> kommerzielles Produkt. Es gibt **keine Garantie und keinen Support**. Die Nutzung erfolgt **auf eigene „Gefahr“**.
> Die App verschiebt Dateien auf deinem Desktop. Dabei achtet sie auf Sicherheit (Kopie prüfen, Journal,
> Rückgängig), trotzdem gilt: Wer wichtige Verknüpfungen hat, legt vorher eine Sicherung an.
> Siehe auch die [Lizenz](LICENSE).

## ✨ Funktionen

### Spiele einsammeln

| | |
|---|---|
| 🧹 **Desktop aufräumen** | Liest die Verknüpfungen (`.lnk`, `.url`) vom eigenen und vom öffentlichen Desktop, erkennt die Spiele darunter und verschiebt sie in den App-Ordner. Jeder Schritt lässt sich rückgängig machen. Die Icons kommen an ihren alten Platz zurück, und wenn der belegt ist, auf den nächsten freien. |
| 🔌 **Launcher einlesen** | Findet installierte Spiele in Steam, Epic (auch im neuen Epic Games Launcher), Ubisoft Connect, EA App, Battle.net und Riot, ganz ohne Desktop-Verknüpfung. Beim Start prüft die App, was dazugekommen oder deinstalliert ist. Deinstallierte Spiele bleiben mit ihrer Spielzeit erhalten. |
| 📂 **Eigene Spiele-Ordner** | Weitere Orte eintragen, zum Beispiel eine zweite Festplatte. Der Dienst wird erkannt und lässt sich pro Ordner und pro Spiel ändern. Spiele ohne Launcher starten direkt über ihre `.exe`. |

### Finden und starten

| | |
|---|---|
| 🗂️ **Game Space** | Cover-Grid oder Liste, Suche, neun Sortierungen (Name, zuletzt gespielt, Spielzeit, Größe …) und Filter nach Plattform, Genre, Tags, Status und Spielzeitraum. |
| ⚡ **Schnellstart** | <kbd>Strg</kbd> + <kbd>K</kbd> öffnet eine Suche wie Spotlight. Ein paar Buchstaben oder Kürzel wie `bg3` tippen, <kbd>Enter</kbd> drücken, Spiel läuft. |
| 🎲 **Was spiele ich heute?** | Die Bühne über „Alle Spiele“ zeigt das zuletzt gespielte Spiel und jeden Tag andere Vorschläge mit Grund, zum Beispiel „Noch nie gespielt“. Wer sich nicht entscheiden kann, lässt das Los entscheiden. |
| 🔖 **Bookmarks** | Guides, Karten oder Programme pro Spiel hinterlegen. Auf Wunsch öffnen sie sich zuerst, 5 Sekunden später startet das Spiel. |

### Ordnung halten

| | |
|---|---|
| 📁 **Sammlungen und Ansichten** | Spiele per Drag & Drop in Sammlungen legen. Ansichten merken sich Filter, Sortierung und Layout. |
| 📝 **Status und Notizen** | „Will ich spielen“, „Spiele ich gerade“, „Durchgespielt“ oder „Abgebrochen“, dazu Notizen, die auch die Suche findet. |
| ☑️ **Mehrere Spiele bearbeiten** | Zusammen markieren und dann taggen, in Sammlungen legen, als Favorit setzen, verstecken oder den Status ändern, mit „Rückgängig“. |
| ⏱️ **Spielzeit** | Erkennt, wann ein Spiel läuft, auch wenn es über Steam, eine Verknüpfung oder schon vor der App gestartet wurde. Zeigt Sitzungen und einen 30-Tage-Verlauf. Standby zählt nicht mit. |
| 💽 **Speicherplatz** | Zeigt, wie viel Platz jedes Spiel belegt und wie voll die Laufwerke sind. Lange nicht gespielte Spiele fallen sofort auf. Die App selbst löscht nichts. |

### Aussehen

| | |
|---|---|
| 🧩 **Boards** | Eigene Startseiten mit Feldern, großen Kacheln, Bannern, Laufbändern und animierten Hintergründen. Mehr dazu [weiter unten](#-boards). |
| 🎨 **Themen** | Sechs Farbthemen (Standard, Tiefsee, Wald, Violett, Glut, Schwarz), eine eigene Akzentfarbe oder automatisch die Farbe vom Cover. |
| ✨ **Lebendige Cover** | Cover neigen sich zur Maus, mit Lichtreflex. Bei „Animationen reduzieren“ in Windows bleiben sie ruhig. |
| 🖼️ **Cover und Infos** | Offizielle Store-Bilder von Steam und Epic, dazu optional IGDB und SteamGridDB. Neue Store-Cover kommen von selbst, frühere bleiben erhalten. Eigene Bilder gehen per Klick oder Drag & Drop. |

### Im Hintergrund

| | |
|---|---|
| 📌 **Tray** | Läuft nach dem Schließen neben der Uhr weiter und zählt die Spielzeit. Auf Wunsch startet die App mit Windows. |
| 💾 **Sicherungen** | Sichert die Bibliothek höchstens einmal am Tag und vor jedem Datenbank-Umbau, mit „Wiederherstellen“ in den Einstellungen. |
| 🔄 **Updates** | Sucht auf Wunsch beim Start nach neuen Versionen, mit den Kanälen „Stabil“ und „Dev“. Alle Updates sind signiert. |
| 🌍 **Deutsch und Englisch** | Umschaltbar in den Einstellungen. Beim ersten Start gilt die Windows-Sprache. |

## 📸 Screenshots

<table>
  <tr>
    <td colspan="2"><img src="docs/screenshots/library.webp" alt="Bibliothek mit Vorschlägen und Cover-Grid"><br><sub><b>Game Space</b> mit Vorschlägen und Cover-Grid</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/follow.webp" alt="Board, dessen Hintergrund dem Spiel unter der Maus folgt"><br><sub><b>Hintergrund folgt dem Spiel</b> unter der Maus</sub></td>
    <td width="50%"><img src="docs/screenshots/boardedit.webp" alt="Board bearbeiten mit offenem Switcher-Menü"><br><sub><b>Board bearbeiten</b>: Kacheln vergrößern, Switcher und Laufbänder einstellen</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/quick.webp" alt="Schnellstart"><br><sub><b>Schnellstart</b> mit <kbd>Strg</kbd> + <kbd>K</kbd></sub></td>
    <td width="50%"><img src="docs/screenshots/detail.webp" alt="Spieldetails"><br><sub><b>Spieldetails</b> mit Status, Notizen und Bookmarks</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/bulk.webp" alt="Mehrere Spiele markiert"><br><sub><b>Mehrere Spiele</b> auf einmal bearbeiten</sub></td>
    <td width="50%"><img src="docs/screenshots/storage.webp" alt="Speicherplatz"><br><sub><b>Speicherplatz</b> nach Laufwerk und Spiel</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/themes.webp" alt="Darstellung in den Einstellungen"><br><sub><b>Themen</b>, hier „Violett“</sub></td>
    <td width="50%"><img src="docs/screenshots/import.webp" alt="Import-Assistent"><br><sub><b>Import-Assistent</b> für den Desktop</sub></td>
  </tr>
</table>

<sub>Die Spiele und Cover auf den Bildern sind erfunden, die Daten sind Beispiele.</sub>

## 📦 Installation

> [!NOTE]
> Es gibt noch **kein stabiles Release**. Bis dahin ist der Dev-Build der Weg zur App. Er entsteht automatisch aus dem
> aktuellen Entwicklungsstand und kann Fehler enthalten.

1. Unter [`dev-latest`](https://github.com/Provadis/PRVDS-Game-Launcher/releases/tag/dev-latest) die Datei
   `PRVDS-Game-Launcher_<Version>_x64-setup.exe` herunterladen.
2. Installieren. Admin-Rechte sind nicht nötig, die App wird nur für den eigenen Windows-Benutzer installiert.
   Der Installer hat kein Windows-Zertifikat, deshalb kann SmartScreen beim ersten Start warnen.
3. In der App „Spiele importieren“ wählen, dann „Vom Desktop“ oder „Aus Launchern“. Spiele auswählen, fertig.
4. In den Einstellungen den Update-Kanal auf „Dev“ stellen, damit neue Dev-Builds als Update ankommen.

Stabile Versionen erscheinen später unter [Releases](https://github.com/Provadis/PRVDS-Game-Launcher/releases).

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

## 🧩 Boards

Ein Board ist eine Startseite, die du selbst anordnest. Über das Haus-Symbol in der Seitenleiste wird es zur Seite, mit
der die App startet. „Bearbeiten“ öffnet den Baukasten, <kbd>Strg</kbd> + <kbd>Z</kbd> nimmt dort bis zu 100 Schritte zurück.

| Baustein | Was er kann |
|---|---|
| **Felder** | Bereiche mit Titel. Spiele per Drag & Drop auf Plätze ziehen, Lücken inklusive. Passt der Inhalt nicht in die Breite, scrollt das Feld seitwärts. |
| **Automatische Felder** | Zeigen von selbst eine Sammlung oder alle Spiele mit einem Status, zum Beispiel „Spiele ich gerade“. |
| **Kachelgrößen** | Normal, Groß (2 × 2) oder Banner (3 × 1), die großen mit Name und Spielzeit. Was im Weg steht, rückt zur Seite. |
| **Switcher** | Mehrere Spiele in einer Kachel, die alle 7 Sekunden wechselt. Unter der Maus hält sie an, damit immer das gezeigte Spiel startet. Mit „Auflösen“ stehen alle Spiele wieder einzeln da. |
| **Laufband** | Ein Switcher als laufende Cover-Reihe, waagerecht oder senkrecht. An der Ecke lässt er sich auf jede Länge ab 2 Covern und auf mehrere Reihen ziehen. |
| **Ausrichten** | Felder rasten an Kanten, Mitte und gleichen Abständen ihrer Nachbarn ein, mit Hilfslinien. Mehrere markierte Felder lassen sich gemeinsam ausrichten und verteilen. |
| **Stil pro Feld** | Standard, Milchglas, ohne Kasten oder mit farbigem Rand, dessen Farbe aus den Covern kommt oder von dir. |
| **Hintergrund** | Sieben eingebaute Szenen, vier davon animiert (Aurora, Lichter, Synthwave, Ozean), oder ein eigenes Bild oder Video, mit Ausrichtung und Abdunkeln. |
| **Hintergrund folgt dem Spiel** | Zeigt das Bild des Spiels unter der Maus. Pro Board im Menü „Hintergrund“ abschaltbar. |

## ⌨️ Tastenkürzel

| Kürzel | Aktion |
|---|---|
| <kbd>Strg</kbd> + <kbd>K</kbd> | Schnellstart öffnen oder schließen |
| <kbd>↑</kbd> <kbd>↓</kbd> | Im Schnellstart ein Spiel auswählen |
| <kbd>Enter</kbd> | Ausgewähltes Spiel starten |
| <kbd>Strg</kbd> oder <kbd>Umschalt</kbd> + <kbd>Enter</kbd> | Details des ausgewählten Spiels öffnen |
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
- Die App ruft von sich aus nur diese Dienste auf: Steam (Cover und Infos), Epic (nur Bilder), SteamGridDB und IGDB
  (nur mit eigenem Key, IGDB meldet sich dafür bei Twitch an) sowie GitHub Releases (Update-Prüfung, lässt sich abschalten). Es gibt **keine Telemetrie**.
- Um Cover und Infos zu finden, gehen Angaben zu deinen Spielen an diese Dienste: Steam bekommt bei Steam-Spielen die
  Steam-ID des Spiels und bei allen anderen Spielen den **Namen**. Mit eigenem Key bekommen auch IGDB den Namen und
  SteamGridDB die Steam-ID oder den Namen. Das gilt für jedes Spiel in der Bibliothek.
- Auf dem öffentlichen Desktop (`C:\Users\Public\Desktop`) darf Windows ohne Admin-Rechte nichts löschen.
  Verknüpfungen von dort werden deshalb kopiert, und das Original bleibt liegen.

## ❓ Häufige Fragen

<details>
<summary><b>Die Spielzeit eines Spiels wird nicht gemessen</b></summary>

Die App erkennt ein Spiel an seinem Installationsordner oder seiner `.exe`. Klappt das nicht, trägst du die `.exe` in
den Spieldetails selbst ein. Gezählt wird nur, solange der Launcher läuft, auch im Tray.

</details>

<details>
<summary><b>Wie bekomme ich meine Icons zurück auf den Desktop?</b></summary>

Einzeln in den Spieldetails, oder alle zusammen in den Einstellungen mit „Alle zurück auf den Desktop“. Das solltest du
auch tun, bevor du die App deinstallierst, denn die Verknüpfungen liegen in ihrem Datenordner. Importierst du ein Spiel
später wieder, sind Spielzeit, Bookmarks, Sammlungen und Plätze auf Boards wieder da.

</details>

<details>
<summary><b>Löscht oder ändert die App meine Spiele?</b></summary>

Nein. Verschoben werden nur Verknüpfungen auf dem Desktop, die Spiele selbst rührt sie nicht an. Zum Deinstallieren
öffnet sie den passenden Launcher.

</details>

<details>
<summary><b>Etwas funktioniert nicht, was nun?</b></summary>

In den Einstellungen bei „Speicherort“ das ausführliche Log einschalten, den Fehler noch einmal auslösen und
„Logs öffnen“ wählen. Damit am besten ein [Issue](https://github.com/Provadis/PRVDS-Game-Launcher/issues) anlegen.

</details>

## 🛠️ Entwicklung

Voraussetzungen: Rust (stable), Node.js 22, unter Windows WebView2 (ist bei Windows 10/11 dabei).

```bash
npm install
npm run tauri dev           # App im Entwicklungsmodus
cargo test --workspace      # Tests in Rust, auch der Tauri-Schicht (ohne Fenster)
npm test                    # Tests der Logik der Oberfläche
npm run test:ui             # Oberfläche im Browser mit nachgestelltem Backend
npm run check               # Typprüfung der Oberfläche
cargo clippy --workspace --all-targets -- -D warnings
npm run tauri build         # Installer unter target/release/bundle
```

Lokale Builds haben keinen Update-Schlüssel, deshalb ist die Update-Funktion dort ausgeschaltet.

### Aufbau

| Ordner | Inhalt |
|---|---|
| `crates/launcher-core` | Kernlogik ohne GUI: Desktop-Scan, sicheres Verschieben, Launcher-Anbindung, Spiele-Ordner, SQLite-Bibliothek, Filter und Sortierung, Boards, Bookmarks, Vorschläge, Cover und Metadaten, Spielzeit, Speicherplatz, Sicherungen, Log |
| `src-tauri` | Tauri-App: Commands, App-Zustand, Prozessüberwachung, Tray, Sicherungen, Updates |
| `src` | Oberfläche (SvelteKit, Svelte 5, TypeScript), Übersetzungen in `src/lib/i18n-en.ts` |
| `scripts` | `version.mjs` für die Versionsnummer |
| `docs` | Ursprünglicher Plan für v1 und Screenshots |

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
| Dev | jeder Push auf `dev`, außer reine Doku-Änderungen (`*.md`, `docs/`, `LICENSE`, `.vscode/`, `dependabot.yml`) | `PRVDS-Game-Launcher_0.5.0-dev.<Build-Nr.>_x64-setup.exe` | Pre-Release `dev-latest` (Kanal „Dev“) |
| Release | Tag `v0.5.0` auf `main` | `PRVDS-Game-Launcher_0.5.0_x64-setup.exe` und `.msi` | Release `v0.5.0` (Kanal „Stabil“) |

Veröffentlicht wird erst, wenn auch die Tests grün sind. Gebaut wird ohne Schlüssel. Danach signiert ein eigener Job
das Update-Paket und prüft die Signatur. Dafür braucht das Repository das Secret `TAURI_SIGNING_PRIVATE_KEY` (plus
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) und die Variable `TAURI_UPDATER_PUBKEY`. Ohne die Variable entstehen weiterhin
Installer als Artefakt, aber kein Release.

Der Job läuft in der GitHub-Umgebung `release` (stabile Releases) oder `dev` (Dev-Builds). Unter „Settings >
Environments“ lässt sich für `release` eine Freigabe verlangen, und die Secrets können dort statt im Repository liegen.
Beide Kanäle nutzen denselben Schlüssel, damit man zwischen ihnen wechseln kann.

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

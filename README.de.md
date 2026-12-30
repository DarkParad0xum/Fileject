# Fileject

[English](README.md)

Fileject ist ein Programm zur Dateiübertragung für Windows mit zwei Seiten nebeneinander: FTP, FTPS, SFTP und WebDAV, eine
Warteschlange, eine Seitenverwaltung und alles, was man für die tägliche Arbeit auf SSH-Servern braucht. Es ist eine einzelne
Exe, die ihre Einstellungen neben sich ablegt, und lässt sich deshalb einfach mitnehmen.

![Hauptfenster: links ein lokaler Ordner, rechts der Server, darunter Warteschlange und Protokoll](docs/screenshots/main.png)

- **Protokolle:** FTP, FTPS (implizit und explizit), SFTP, WebDAV über HTTP und HTTPS und FXP von Server zu Server.
- **Warteschlange:** Übertragungen sammeln, anhalten, sortieren, speichern und nach Zeitplan starten. Regeln entscheiden, was mit
  vorhandenen Dateien passiert.
- **SSH:** Anmelden mit Schlüsseldatei (`.ppk` oder OpenSSH) oder Pageant, Schlüssel erstellen und verwalten, Sitzung in PuTTY öffnen.
- **Bearbeiten auf dem Server:** Datei im eingebauten oder eigenen Editor öffnen, jedes Speichern lädt sie wieder hoch.
- **Gemeinsames Blättern in beiden Seiten, Ordnervergleich, Dateisuche, Lesezeichen, Filter** und frei belegbare Tastenkürzel.
- **Sieben Sprachen:** Deutsch, Englisch, Französisch, Spanisch, Italienisch, Portugiesisch und Niederländisch. Helle und dunkle Themes. Gezeichnet wird auf der CPU, eine Grafikkarte ist nicht nötig. Das macht
  Fileject auch über Remotedesktop angenehm.

## Loslegen

Nötig ist Windows 10 oder 11 mit 64 Bit oder ein passender Windows Server. Die Pakete stehen unter
[Releases](https://github.com/DarkParad0xum/Fileject/releases):

| Paket | Für |
| --- | --- |
| `Fileject-<Version>-windows-x64-portable.zip` | in einen beliebigen beschreibbaren Ordner entpacken und `Fileject.exe` starten |
| `Fileject-<Version>-windows-x64-user.msi` | Installation nur für den eigenen Benutzer mit Eintrag im Startmenü, ohne Adminrechte |

Die Pakete tragen kein Zertifikat zur Codesignatur, Windows zeigt beim ersten Start deshalb vielleicht eine Warnung. Die Prüfsummen
stehen bei jedem Release in `SHA256SUMS.txt`.

`F4` öffnet die Seitenverwaltung, `F8` ist für eine einmalige Verbindung und `F1` zeigt eine Kurzanleitung. Seiten aus FileZilla
lassen sich mit *Seiten > Seiten importieren* übernehmen.

| Seitenverwaltung | Attribute mit Besitzer und Gruppe |
| --- | --- |
| ![Seitenverwaltung mit Gruppen](docs/screenshots/site-manager.png) | ![Attribute](docs/screenshots/attributes.png) |

## Updates

Fileject fragt bei jedem Start und alle 7 Tage bei GitHub nach einer neuen Version, dazu von Hand über *Hilfe > Nach Updates suchen*.
Zuerst stehen die Änderungen da, dann entscheidet man selbst. Installiert wird nur, wenn Signatur und Prüfsumme stimmen. Die
automatische Suche lässt sich unter *Optionen > Einstellungen* abschalten. Sonst wird nichts verschickt.

## Eigene Daten

Diese Dateien liegen neben der Exe, bei der MSI also in `%LOCALAPPDATA%\Programs\Fileject`:

| Datei | Inhalt |
| --- | --- |
| `settings.json` | Einstellungen |
| `sites.json` | Seiten samt gespeicherten Passwörtern |
| `trusted.json` | angenommene Zertifikate |
| `known_hosts` | bekannte SSH-Hosts im Format von OpenSSH |
| `Keys\` | eigene SSH-Schlüssel |

**Passwörter:** Ab Werk sind gespeicherte Passwörter nur verschleiert. Wer an die `sites.json` kommt, kann sie auslesen.
*Sicherheit > Passwort der Seitenverwaltung festlegen* verschlüsselt die Datei mit einem eigenen Passwort, Fileject fragt dann beim
Start danach. Das gilt nicht für Proxy-Passwörter in der `settings.json` und für Dateien, die mit *Seiten > Exportieren* entstehen.

## SSH-Schlüssel

*Optionen > SSH-Schlüsselverwaltung* hat vier Reiter:

- **Schlüssel:** alle aus `Keys\`, `%USERPROFILE%\.ssh` und weiteren Ordnern nach Wahl. Erstellen (Ed25519, RSA 4096), umbenennen,
  Kommentar und Passphrase ändern, als `.ppk` speichern, öffentlichen Schlüssel kopieren, in den Papierkorb legen.
- **config:** die Host-Einträge aus `%USERPROFILE%\.ssh\config`. Fileject selbst nutzt sie nicht.
- **Bekannte Hosts:** die `known_hosts` von Fileject. Die in `.ssh` bleibt unberührt.
- **Zertifikate:** angenommene FTPS-Zertifikate.

![Einstellungen](docs/screenshots/preferences.png)

## Startparameter

| Parameter | Wirkung |
| --- | --- |
| `ftp://user:pass@host:port/pfad` | direkt verbinden, auch mit `ftps://`, `ftpes://`, `sftp://`, `http://` und `https://` (WebDAV) |
| `-site="Gruppe\Seite"` | mit einer gespeicherten Seite verbinden, das nutzen Desktopverknüpfungen |
| `-non-portable` | Daten nach `%APPDATA%\Fileject` statt neben die Exe |
| `-datafolder=<Pfad>` | Daten in einen Ordner nach Wahl |
| `--site-manager`, `--quick-connect` | dieses Fenster beim Start öffnen |
| `--screenshot <Datei.png>` | Bild des Fensters speichern und beenden, für Tests |

## Selbst bauen

Nötig sind Rust mit dem Target `x86_64-pc-windows-msvc` und die Visual Studio Build Tools.

```powershell
cargo build --release
```

Das Programm liegt dann unter `target\release\Fileject.exe` und braucht keine weiteren Dateien. `cargo test` startet die Tests.
`make-release.ps1` baut die Pakete, für die MSI braucht es [WiX 5](https://wixtoolset.org).

| Ordner | Inhalt |
| --- | --- |
| `src\` | das Programm, eine Datei je Bereich, `src\sshkeys\` für alles rund um Schlüssel |
| `Language\` | je Sprache eine Datei, `cargo test` meldet fehlende Texte |
| `vendor\frameject\` | Fenster, Themes, Schrift und Zeichnen, eine Kopie, die ein Test auf Änderungen prüft |
| `tools\` | `licenses.py`, nach Änderungen an den Rust-Paketen aufrufen |

## Übersetzen

Ohne eigene Wahl unter *Ansicht > Sprache* richtet sich Fileject nach Windows. Französisch, Spanisch, Italienisch, Portugiesisch
und Niederländisch sind mit KI-Unterstützung übersetzt und noch nicht von Muttersprachlern geprüft. Korrekturen gern als Issue.

Für eine weitere Sprache legt *Ansicht > Sprache > Übersetzen* eine Vorlage an, über jeder Zeile steht der englische Text. Gefunden
werden die Texte über dessen CRC32. *Sprachdatei installieren* lädt eine Datei von woanders.

## Lizenz

Fileject steht unter der [MIT-Lizenz](LICENSE), ebenso die Kopie von Frameject. Die Lizenzen der eingebauten Pakete stehen in
[assets/LICENSES.txt](assets/LICENSES.txt) und im Programm unter *Hilfe > Über Fileject*.

Produktnamen wie PuTTY, FileZilla und Windows gehören ihren Inhabern. Fileject steht mit ihnen in keiner Verbindung.

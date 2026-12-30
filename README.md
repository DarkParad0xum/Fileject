# Fileject

[Deutsch](README.de.md)

Fileject is a file transfer client for Windows with two panes: FTP, FTPS, SFTP and WebDAV, a queue, a site manager and
everything you need for daily work on SSH servers. It is a single exe that keeps its settings next to itself, so you can take
it with you.

![Main window: local folder on the left, server on the right, queue and log below](docs/screenshots/main.png)

- **Protocols:** FTP, FTPS (implicit and explicit), SFTP, WebDAV over HTTP and HTTPS, and FXP from server to server.
- **Queue:** collect transfers, pause, sort, save them and run them on a schedule. Rules decide what happens to existing files.
- **SSH:** log in with a key file (`.ppk` or OpenSSH) or Pageant, create and manage keys, open the session in PuTTY.
- **Edit on the server:** open a file with the built-in editor or your own, every time you save it, it is uploaded again.
- **Synchronized browsing, folder comparison, file search, bookmarks, filters** and shortcuts you can assign freely.
- **Seven languages:** English, German, French, Spanish, Italian, Portuguese and Dutch. Light and dark themes. Everything is drawn by the CPU, no graphics card needed, which also makes it
  comfortable over Remote Desktop.

## Getting started

You need 64-bit Windows 10 or 11 or a matching Windows Server. Download one of the packages from the
[Releases](https://github.com/DarkParad0xum/Fileject/releases) page:

| Package | For |
| --- | --- |
| `Fileject-<version>-windows-x64-portable.zip` | unpack it to any folder you can write to and start `Fileject.exe` |
| `Fileject-<version>-windows-x64-user.msi` | installs for your own user with an entry in the start menu, no admin rights needed |

The packages are not signed with a code signing certificate, so Windows may show a warning on the first start. The checksums
are listed in `SHA256SUMS.txt` with every release.

`F4` opens the Site Manager, `F8` is for a one-time connection and `F1` shows a quick guide. Sites from FileZilla can be taken
over with *Sites > Import Sites*.

| Site Manager | Attributes with owner and group |
| --- | --- |
| ![Site Manager with groups](docs/screenshots/site-manager.png) | ![Attributes](docs/screenshots/attributes.png) |

## Updates

Fileject asks GitHub for a new version at every start and every 7 days, or when you choose *Help > Check for updates*. You see the
changes first and decide whether to install. An update is only installed if its signature and its checksum are right. The
automatic check can be turned off under *Options > Preferences*. Nothing else is sent anywhere.

## Your data

These files are kept next to the exe, with the MSI in `%LOCALAPPDATA%\Programs\Fileject`:

| File | Content |
| --- | --- |
| `settings.json` | settings |
| `sites.json` | sites, including saved passwords |
| `trusted.json` | accepted certificates |
| `known_hosts` | known SSH hosts, in the format of OpenSSH |
| `Keys\` | your own SSH keys |

**Passwords:** without further steps, saved passwords are only obscured. Anyone who gets hold of `sites.json` can recover them.
*Security > Set Site Manager Password* encrypts the file with a password of yours, Fileject then asks
for it at the start. This does not cover proxy passwords in `settings.json` and files you write with *Sites > Export*.

## SSH keys

*Options > SSH Key Management* has four tabs:

- **Keys:** everything in `Keys\`, `%USERPROFILE%\.ssh` and further folders of your choice. Create keys (Ed25519, RSA 4096),
  rename them, change comment and passphrase, save them as `.ppk`, copy the public key or move them to the recycle bin.
- **config:** the host entries of `%USERPROFILE%\.ssh\config`. Fileject itself does not use them.
- **Known hosts:** the `known_hosts` of Fileject. The one in `.ssh` is not touched.
- **Certificates:** the FTPS certificates you have accepted.

![Preferences](docs/screenshots/preferences.png)

## Command line

| Argument | Effect |
| --- | --- |
| `ftp://user:pass@host:port/path` | connect right away, also with `ftps://`, `ftpes://`, `sftp://`, `http://` and `https://` (WebDAV) |
| `-site="Group\Site"` | connect to a saved site, used by desktop shortcuts |
| `-non-portable` | keep the data in `%APPDATA%\Fileject` instead of next to the exe |
| `-datafolder=<path>` | keep the data in a folder of your choice |
| `--site-manager`, `--quick-connect` | open this window at the start |
| `--screenshot <file.png>` | save a picture of the window and exit, for tests |

## Building it yourself

You need Rust with the target `x86_64-pc-windows-msvc` and the Visual Studio Build Tools.

```powershell
cargo build --release
```

The program is then in `target\release\Fileject.exe` and needs no other files. `cargo test` runs the tests. `make-release.ps1`
builds the packages, for the MSI it needs [WiX 5](https://wixtoolset.org).

| Folder | Content |
| --- | --- |
| `src\` | the program, one file per area, `src\sshkeys\` for everything about keys |
| `Language\` | one file per language, `cargo test` reports missing texts |
| `vendor\frameject\` | window, themes, font and drawing, a copy that a test checks for changes |
| `tools\` | `licenses.py`, to be run after changes to the Rust packages |

Comments in the source are mostly in German.

## Translating

Unless you choose a language under *View > Language*, Fileject follows Windows. French, Spanish, Italian, Portuguese and Dutch
were translated with AI assistance and have not been checked by native speakers yet. Corrections are welcome as an issue.

For another language, choose *View > Language > Translate*: it creates a template with the English text above every line. Texts
are looked up by the CRC32 of the English text. *Install Language File* loads a file from somewhere else.

## License

Fileject is available under the [MIT License](LICENSE), and so is the copy of Frameject. The licenses of the packages built into
the program are in [assets/LICENSES.txt](assets/LICENSES.txt) and in the program under *Help > About*.

Product names such as PuTTY, FileZilla and Windows belong to their owners. Fileject is not affiliated with them.

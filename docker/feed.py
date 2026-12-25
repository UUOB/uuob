#!/usr/bin/env python3
"""Writes what the public downloads repo holds besides the files themselves.

  feed.py <repo> <app> <Name> <version> <dist>   the app's update feed, <dist>/releases/<app>.json,
                                                 and its Homebrew cask, <dist>/releases/Casks/
  feed.py <repo> --page <checkout>               the downloads page, README.md, from the feeds
  feed.py <repo> --rows <checkout>               only the table of versions on that page
(The F-Droid repo is written by docker/fdroid.sh.)

The feed is the one Tauri's updater reads, with Android next to the Mac
(see crates/uuob-update). Called by release.sh.
"""
import datetime
import hashlib
import json
import pathlib
import sys

repo = sys.argv[1]
# The F-Droid repo's signing key (docker/fdroid.sh prints it); F-Droid apps check it.
FDROID_KEY = "3BE594965991D33F960870832B42EC62690731D45EEB13158B7C2A732A12ABA8"
# In the order to install them in: the name, and the one-line description Homebrew shows.
APPS = {
    "uuob": ("UUOB", "Your own backend: links your devices and keeps your apps' data on them"),
    "tasks": ("Tasks", "Tasks, kept in your own UUOB"),
    "calendar": ("Calendar", "Calendar, kept in your own UUOB"),
    "photos": ("Photos", "Photos and videos, kept in your own UUOB"),
}


def feed(app, name, version, dist):
    dist = pathlib.Path(dist)
    base = f"https://github.com/{repo}/releases/download/{app}-v{version}/{name}-{version}"

    def file(suffix):
        return {"url": f"{base}-{suffix}", "signature": (dist / f"{name}-{version}-{suffix}.sig").read_text().strip()}

    mac = file("mac.app.tar.gz")  # Apple silicon only: Intel Macs are no longer offered updates
    platforms = {"android-aarch64": file("arm64.apk"), "darwin-aarch64": mac}
    if app == "uuob":
        # The uuob program for Linux (servers, a Raspberry Pi), which updates itself
        # when another device asks. Named as Rust names the machine.
        for arch, machine in (("arm64", "aarch64"), ("amd64", "x86_64")):
            program = f"uuob-{version}-linux-{arch}"
            platforms[f"linux-{machine}"] = {
                "url": f"https://github.com/{repo}/releases/download/uuob-v{version}/{program}",
                "signature": (dist / f"{program}.sig").read_text().strip(),
            }
    if (dist / f"{name}-{version}-amd64.deb.sig").exists():
        # The window on Linux, for the downloads page. A name of its own: "linux-x86_64" is
        # what the uuob program updates itself to, and a package must never land there.
        platforms["linux-x86_64-deb"] = file("amd64.deb")
    # No "name": Tauri's updater takes one for the version, and then can't read the feed.
    out = {
        "version": version,
        "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms,
    }
    (dist / "releases" / f"{app}.json").write_text(json.dumps(out, indent=2) + "\n")

    # Homebrew: the same repo is a tap, so `brew upgrade` follows the releases too.
    token = "uuob" if app == "uuob" else f"uuob-{app}"
    dmg = hashlib.sha256((dist / f"{name}-{version}-mac.dmg").read_bytes()).hexdigest()
    casks = dist / "releases" / "Casks"
    bundle = "app.uuob" if app == "uuob" else f"app.uuob.{app}"
    casks.mkdir(exist_ok=True)
    (casks / f"{token}.rb").write_text(f'''cask "{token}" do
  version "{version}"
  sha256 "{dmg}"

  url "https://github.com/{repo}/releases/download/{app}-v#{{version}}/{name}-#{{version}}-mac.dmg"
  name "{name}"
  desc "{APPS[app][1]}"
  homepage "https://github.com/{repo}"

  depends_on arch: :arm64

  app "{name}.app"

  # Quit before an upgrade; brew upgrade then reopens it if it was running.
  uninstall quit: "{bundle}"
end
''')


def page(checkout, rows_only=False):
    """The downloads page. An app's release refreshes only the table of
    versions: the rest of the page is UUOB's to write."""
    checkout = pathlib.Path(checkout)
    rows = []
    for app, (name, _) in APPS.items():
        path = checkout / f"{app}.json"
        if not path.exists():
            continue
        f = json.loads(path.read_text())
        apk = f["platforms"]["android-aarch64"]["url"]
        dmg = f["platforms"]["darwin-aarch64"]["url"].replace(".app.tar.gz", ".dmg")
        deb = f["platforms"].get("linux-x86_64-deb")
        deb = f"[Download for Linux]({deb['url']})" if deb else "–"
        rows.append(f"| **{name}** | {f['version']} | [Download for Android]({apk}) | [Download for Mac]({dmg}) | {deb} |")
    if rows_only:
        old = (checkout / "README.md").read_text().split("\n")
        table = [i for i, line in enumerate(old) if line.startswith("| **")]
        old[table[0] - 2 : table[-1] + 1] = HEADER + rows
        (checkout / "README.md").write_text("\n".join(old))
        return
    user, name = repo.split("/")
    fdroid = f"https://{user}.github.io/{name}/fdroid/repo?fingerprint={FDROID_KEY}"
    uuob = json.loads((checkout / "uuob.json").read_text())["version"]
    linux = f"https://github.com/{repo}/releases/download/uuob-v{uuob}/uuob-{uuob}-linux"
    (checkout / "README.md").write_text(
        PAGE.format(header="\n".join(HEADER), rows="\n".join(rows), uuob=uuob, repo=repo, tap=repo.replace("-releases", ""), fdroid=fdroid, linux=linux)
    )


HEADER = ["| App | Version | Android | Mac | Linux |", "| --- | --- | --- | --- | --- |"]

PAGE = """# UUOB downloads

UUOB is your own backend: it runs on your devices, links them into one
end-to-end encrypted network and keeps your apps' data there. Tasks,
Calendar and Photos are apps that use it.

All of it is open source: [github.com/UUOB](https://github.com/UUOB).

{header}
{rows}

## Installing

Install **UUOB first**, then the other apps, all on the same device.

On a device that has no UUOB (a tablet, a second phone), install only the apps. In UUOB on one of your
other devices choose **Apps → Connect with a code** and type the code into the app: it then uses your
UUOB on your other devices, whichever of them is on.

- **Android** (arm64 phones): open the link on the phone and allow your browser to install apps when asked.
- **Android with F-Droid** (or another F-Droid app, such as Droid-ify): add this repository, then install
  and update the apps from there.

  ```
  {fdroid}
  ```
- **Mac** (Apple silicon): open the file and drag the app to Applications. The apps are not signed
  with an Apple developer account, so the first time macOS blocks them: go to System Settings → Privacy &
  Security and choose **Open Anyway**.
- **Mac with Homebrew**: this repo is also a tap.

  ```bash
  brew tap {tap} https://github.com/{repo}
  brew install --cask uuob uuob-tasks uuob-calendar uuob-photos
  ```

  `brew upgrade` then follows new versions. The first-open step above still applies.

- **Linux** (Intel/AMD; Ubuntu 24.04, Debian 13 or newer): open the file with your software installer, or
  install it from a terminal, one file at a time:

  ```bash
  sudo apt install ./UUOB-{uuob}-amd64.deb
  ```

  New versions install the same way and keep your data.

## On a server or a Raspberry Pi

UUOB also runs without a window. One line installs it on Linux (Raspberry Pi OS 12 or Debian 12 and newer,
ARM and Intel/AMD) and asks whether it should start by itself when the computer turns on; run the same
line again to update it:

```bash
curl -fsSL https://raw.githubusercontent.com/{repo}/main/install.sh | sh
```

Then join your network and, if this computer should keep a copy of everything, make it a storage device:

```bash
uuob join <code>         # the code from Devices → Add a device on your Mac or phone
uuob keep on
uuob autostart on|off    # start by itself when the computer turns on, or only with `uuob run`
```

`uuob help` lists the other commands. The program by itself: [ARM (Raspberry Pi)]({linux}-arm64),
[Intel/AMD]({linux}-amd64).

## Updating

On a Mac, each app updates itself: when a newer version is published here, the app shows an **Update** button.
Every update is signed, and the app checks the signature before installing it.

Version 0.3 changes the code that connects an app (words instead of six digits), so update UUOB and the
apps together. Devices on 0.3 and 0.2 sync with each other; devices on 0.1 do not sync with newer ones.
"""

if sys.argv[2] in ("--page", "--rows"):
    page(sys.argv[3], rows_only=sys.argv[2] == "--rows")
else:
    feed(*sys.argv[2:6])

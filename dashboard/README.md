# dhmis-dash: the DHMIS dashboard

One small program (Rust, ~2.5 MB) that serves a web page with:

- **a tab per engagement** (every folder in `engagements/` except `_TEMPLATE`) plus a `general` tab;
- **a Claude terminal per tab**: a real `claude` session, started the first time you open the tab. It keeps running
  when you close the browser, and every screen that connects (PC, phone) sees the same session;
- **an open canvas**: Claude (the Lead) on the left, and a card for every worker `agent/delegate.py` starts from that
  tab, with its whole output live. A reviewer/tester run (`--after <run id>`) is wired to the run it checks.
  **Input** on a card shows what the Lead asked and the full prompt the worker got.

**Kali / Linux only** (x86_64 or arm64). On Windows, run DHMIS in a Kali VM or WSL2 Kali and open the page from
the Windows browser.

## Get it (once)

```bash
./dashboard/get.sh          # downloads the ready-made program: no Rust or Node.js needed
```

That takes the latest GitHub Release of this repo. No release yet, or you changed the dashboard? Build it yourself:

```bash
sudo apt install cargo rustc nodejs npm     # once
./dashboard/build.sh                        # -> dashboard/bin/dhmis-dash
```

## Run (from the DHMIS folder)

```bash
./dashboard/bin/dhmis-dash                      # this machine only: http://127.0.0.1:8765
./dashboard/bin/dhmis-dash --host 100.x.y.z     # your NetBird IP: reach it from your phone over the VPN
./dashboard/bin/dhmis-dash --host 0.0.0.0       # every network the VM is on (not recommended)
```

| Flag | Default | What |
|---|---|---|
| `--host` | `127.0.0.1` | Where it listens. Anything else prints a warning. |
| `--port` | `8765` | |
| `--root` | found from the current folder | The DHMIS folder. |
| `--cmd` | `claude` | What each tab runs (`--cmd bash` to try it without using Claude). |

> **No login and plain HTTP yet.** Whoever can reach the address gets a Claude terminal (a shell) on the VM. Keep it
> on 127.0.0.1 or your NetBird IP; prefer the NetBird IP over 0.0.0.0, which also opens it on every other network.
> Other websites open in your browser can't use it: requests from another origin, or by a host *name* instead of an
> IP / `localhost`, are refused (open it as `http://<ip>:8765`, not via a DNS name).

## Files (per engagement)

On an engagement tab, **Files** (top right) opens everything in `engagements/<name>/`: GOAL.md, SCOPE.md, findings,
notes, scans, loot, the report. Click a file to edit it, **Save** or Ctrl+S to write it. **+ New file** makes a new one
(folders in its path are created when you save).

- If Claude or a worker changes the file while you have it open: no edits of yours yet → it reloads by itself;
  unsaved edits → Save asks whether to keep yours or load theirs. Nothing is overwritten silently.
- Binary files and files over 5 MB are listed but can't be opened. Symlinks are shown but never followed: the panel
  can't reach anything outside the engagement folder.
- Line endings and file permissions are kept as they were (a `chmod 600` file in `loot/` stays 600).
- The `general` tab has no folder, so it has no Files button.

## How the cards get there

Each tab starts `claude` with `DHMIS_ENGAGEMENT=<tab>`. `delegate.py` inherits it and writes every step of every run
to `.worker/events.jsonl` (uncut, tagged with run id, engagement and role), and each worker's full prompt to
`.worker/run-<id>.prompt.md`. The dashboard tails that file. `live.log` is unchanged. Runs started outside a
dashboard tab show on `general`.

## Develop the page

```bash
./dashboard/bin/dhmis-dash &           # the API + terminals on :8765
cd dashboard/web && npm run dev                  # the page with live reload; it talks to :8765
```

## Publishing a release (maintainer)

`.github/workflows/dashboard-release.yml` builds both Linux versions on GitHub and attaches them to a release:

```bash
git tag v0.1.0 && git push origin v0.1.0
```

The repo must be public for `get.sh` to download without signing in.

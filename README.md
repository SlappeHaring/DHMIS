# DHMIS: Delegate, Hunt, Managed In Scope

**An AI pentest team, Claude leading.**

A working folder for an **authorised** penetration-testing engagement, where **Claude leads** and **cheaper AI models
do the work**. It is the cyber fork of the [Multi-Agent](https://github.com/SlappeHaring/Multi-Agent) template: same
safety engine, plus one new capability — an **executor** that can run security tools — kept in its own repo so that
command-running never lands in your safe app/game projects.

> ## ⚠️ Authorisation first — read your engagement's `SCOPE.md`
> This tool runs scanners and exploits. Use it **only** against systems you own or have **written permission** to
> test: your homelab, a Metasploitable VM, a TryHackMe/HTB box on your own account. Each engagement's
> `engagements/<name>/SCOPE.md` lists the authorised
> targets; **every run reads it, and nothing outside it is ever touched.** Testing systems you are not authorised to
> test is illegal. Run the whole thing on an isolated VM (Kali); nothing leaves it.

## Why would you want this?

- **No API keys?** No pay-per-token bills you can't predict?
- **Only subscriptions?** Claude, ChatGPT Plus, Google AI Pro, and you're already paying for them?
- **Still want to use them as a team of pentest agents?** One smart lead, several cheap workers, all on those plans?

**I got you.** DHMIS turns the subscriptions you already have into a small AI pentest team.
Claude plans, checks and writes up, and cheaper models (Gemini through agy, GPT through Codex) do the legwork.
You pay no extra per token and need no API keys.

### Built with security first

AI agents that run scanners and exploits must never go off the rails, so every worker is kept in check.
They can only do their one job, only against targets you authorised. Some examples:

- **Scope is law:** every engagement has a `SCOPE.md` with the authorised targets. Hooks block executor and
  HexStrike runs against anything outside it.
- **Scope levels:** 1 recon · 2 scan · 3 exploit · 4 god-mode. A worker tool above the level is refused, and DoS or
  destructive tools are blocked below level 4.
- **Only one worker type runs commands:** the executor, and only the tools on its allowlist (`exec_allow`).
  `nmap x; rm -rf ~`, `bash -c "..."`, `$(...)` tricks or a fake `./nmap` stop the worker on the spot.
- **Budgets and loop detection:** at most 100 commands per run (`--max-commands`), and a worker that repeats the
  same command is stopped.
- **Everything is logged:** every command and its full output lands in `.worker/`, so nothing runs unseen.
- **No leaks to the web:** only researcher workers may search the web, and a search that contains an IP, hostname or
  engagement name is stopped live (`WEB LEAK`).
- **Secrets stay secret:** `.env` files, keys and credentials are never sent to a worker.
- **Engagement data stays out of git:** scans, loot and findings are git-ignored, and hooks refuse to commit them.
- **Sandboxed workers:** no files outside the project, no git, and (except the executor) no commands.
- **Claude reviews before anything risky runs:** every PoC is checked by a security-reviewer and by Claude before the
  executor goes near a target.

## The idea in one paragraph

Claude (in Claude Code) is the **boss**: it reads the goal and scope, plans, writes exact instructions, checks every
result, and keeps the write-up. The work — summarising scans, researching CVEs, writing a PoC, running a tool — is
handed to **cheaper AI models** ("workers") on subscriptions you already have. Workers are fast but make mistakes, so
nothing they do is trusted until Claude has checked it. Among workers, only one kind — the **executor** — is allowed
to run commands at all, and only an allowlisted set against the authorised targets. Claude itself (the Lead) may run
security tools directly on the VM, always inside `SCOPE.md`.

## Setting up (on the Kali VM)

1. Clone this repo onto the isolated VM:
   ```bash
   git clone https://github.com/SlappeHaring/DHMIS.git
   cd DHMIS
   ```
2. Set up the tools (you don't need everything): see [agent/setup/README.md](agent/setup/README.md). No API keys —
   workers run through **agy** (Google AI Pro) and **Codex** (ChatGPT plan). For live tool-running, install
   **HexStrike** and connect Claude over MCP: [agent/setup/hexstrike.md](agent/setup/hexstrike.md).
3. Start an engagement from the skeleton: `cp -r engagements/_TEMPLATE engagements/<name>` (one folder per
   engagement, git-ignored). Fill in `engagements/<name>/SCOPE.md` (authorised targets + hard rules — **do this
   before anything runs**) and `engagements/<name>/GOAL.md` (what you want tested, in your own words).
4. Copy the project template to the repo root: `cp PROJECT.example.md PROJECT.md` (Claude fills it in next; the
   filled copy stays local and is never committed).
5. (Optional) Get the dashboard, to see everything live in your browser (or on your phone over a VPN):
   `./dashboard/get.sh` then `./dashboard/bin/dhmis-dash` and open http://127.0.0.1:8765. Nothing to install. See
   [The dashboard](#the-dashboard-optional) below.
6. Open the folder in Claude Code (or a dashboard tab's Claude node) and say "let's start". Claude confirms which
   engagement is active, checks which worker tools you have, confirms scope, proposes the roles, and fills in
   `PROJECT.md` (the check command, the executor allowlist, worker notes).
7. Then ask Claude for work ("enumerate services on the box"). It plans, hands pieces out, checks them, and writes up.

## The dashboard (optional)

A web page that shows everything live. Kali / Linux only; works from your phone over a VPN too.
- **A tab per engagement**, each with its own Claude: the **Claude CLI runs inside the Lead node** on an open canvas
  (type straight into it; ⤢ makes it big).
- **A card per worker** branching off the Lead, with its whole output as it happens; a reviewer/tester is wired to the
  run it checks. **Input** shows what Claude asked and the full prompt the worker got.
- **Finished workers move to History** after 30 s, so the canvas stays readable.

```bash
./dashboard/get.sh           # download the ready-made program (no Rust or Node.js needed)
./dashboard/bin/dhmis-dash   # then open http://127.0.0.1:8765
./dashboard/bin/dhmis-dash --host <vpn-ip>   # reach it from your phone (no login yet: keep it on your own network)
```

Details, flags and building it yourself: [dashboard/README.md](dashboard/README.md).

## The pieces

| Piece | What it is, simply |
|---|---|
| **Lead** | Claude. Plans, checks, decides, writes the report. Can also run HexStrike tools directly over MCP. |
| **Worker** | A cheaper AI model that does one small, clearly described job. |
| **Model** | The "brain" (Gemini, GPT, Claude Sonnet, ...). On its own a model can only send back text. |
| **Harness** | The program that lets a model act on the VM: **agy** (Google's Antigravity CLI) or **Codex CLI** (OpenAI). It asks the model what it wants to do, checks if it's allowed, and does it. |
| **Role** | A job description for a worker: what it does, which models may do it, and its rules. |
| **`agent/delegate.py`** | The one script that sends a job to a worker: picks the model, adds the rules, runs it safely, logs it, reports back. |
| **HexStrike** | An MCP server that exposes security tools (nmap, nuclei, ...) to the Lead and the executor. |

## Roles

Every role is one small file in `agent/roles/`. It has a **base** (which decides what it is allowed to do), a
**model chain** (first choice, then fallbacks), and a few **rules**.

| Base | Allowed to |
|---|---|
| builder | make and change files |
| tester | write tests/checks (only in the test folder) |
| reviewer | read only, never change anything |
| researcher | read only, **plus the web** (search + read pages); never a target's address in a search |
| scribe | write documents (`.md`) only |
| **executor** | **run an allowlist of commands (or HexStrike over MCP)** — the only base that runs anything |

The cyber roles:

| Role | Base | What it does | Models (1st → fallback) |
|---|---|---|---|
| `host-researcher` | researcher | Researches one scanned host on the web: what it is, its value, which CVEs really apply | GPT-6 Astra (high) → agy Opus → GPT-6.1 Sol |
| `cve-researcher` | researcher | Checks the CVEs for a list of services/versions on the web | GPT-6 Astra (high) → agy Opus |
| `recon-analyst` | scribe | Turns big tool output into a few short findings | Gemini Flash Low → GPT-6 Luna |
| `exploit-builder` | builder | Writes a PoC for one vuln, for the Lead to review | GPT-6 Astra (high) → agy Opus → agy Sonnet |
| `finding-scribe` | scribe | Writes one confirmed finding into the YAML template | Gemini Flash Low → GPT-6 Luna |
| `executor` | executor | Runs the allowlisted tools / HexStrike | GPT-6.1 Sol → Gemini Flash Medium |
| `security-reviewer` | reviewer | Audits a PoC/change for safety before it runs | GPT-6 Astra → agy Opus → agy Sonnet |
| `report-scribe` | scribe | Writes the findings report | Gemini Flash Low → GPT-6 Luna |

Generic helpers (builder, tester, reviewer) also remain. A tester or reviewer
never uses the same model family as the work it checks: `delegate.py` skips that family. Full routing and ratings:
[agent/MODELS.md](agent/MODELS.md). To make your own role, copy [templates/roles/ROLE-TEMPLATE.md](templates/roles/ROLE-TEMPLATE.md).

## Two modes: full and claude

Set `mode:` in `PROJECT.md`:
- **full** (default): workers run on **agy** (Google AI Pro) and **Codex** (ChatGPT plan).
- **claude**: for people without agy or Codex. Workers are headless **Claude Code** (Haiku / Sonnet / Opus) on your
  Claude plan, locked down with `--safe-mode --restricted`: no CLAUDE.md, no hooks, only the tools their role allows.
  It uses the same plan limits as the Lead, so it is slower to scale.

Every role's model chain ends with `claude:` entries; full mode skips them, claude mode uses only them.

## The recon pipeline: scan, rank, split the work

`agent/recon.py` does the mechanical part so the Lead never reads raw scan output (settings and scoring:
`agent/recon.yaml`, all in YAML so it is easy to read and edit):

1. **discover**: nmap finds the live hosts in `SCOPE.md`; one `hosts/<ip>/host.yaml` per in-scope host. Hosts outside
   scope are listed and never scanned.
2. **scan**: a full port/version/vulners scan per host (several at once), plus searchsploit. CVEs come from tools only.
3. **research**: a big-thinking `host-researcher` per host checks the CVEs on the web (NVD, vendor, CISA KEV) and says
   what the host is and how valuable it is. It gets a label (`host-03`), never the IP. **merge** puts the result in
   the host file; a CVE without a source is dropped.
4. **status**: every host ranked by a fixed formula (worst CVSS, public exploit, KEV, services, role such as domain
   controller, research value) into **big / medium / small fish**.
5. **Big fish**: you and Claude together. **Medium / small**: the workers (GPT-6 Astra, agy Opus/Sonnet, Gemini).
   Every exploit is still reviewed by the security-reviewer and by Claude before anything runs it.
6. **Findings**: Gemini Flash fills one `templates/finding.yaml` per confirmed finding; Claude checks it.

Watch it all live: the dashboard, or `tail -f .worker/live.log`. At most 3 agy, 2 Codex and 3 Claude workers run at once (`max_*` in
`PROJECT.md`); more wait their turn.

## The executor: the worker that runs commands

Every other **worker** base is command-less (the safety engine inherited from the template). The executor inverts
that, under tight controls that `delegate.py` enforces (the Lead itself runs tools directly, outside these controls
but inside `SCOPE.md`):

- **Allowlist.** It runs only the binaries in `PROJECT.md` `exec_allow` (e.g. `nmap`), or HexStrike tools over MCP.
  *Every* program in a command must be on the list: `nmap x; rm -rf ~`, `nmap x | tee f` or `bash -c "nmap x; id"`
  fail, and so does anything hidden in `$(...)` or backticks, or a look-alike such as `./nmap`. Commands are checked
  the moment they start (Codex and agy): a breach stops the worker at once (exit 4). An empty allowlist runs nothing.
- **Scope.** It must act only on the targets in `SCOPE.md`. Read-only enumeration first; anything destructive waits
  for the Lead.
- **Budget and loop detection.** Capped at `--max-commands` (default 100) per run; a run that repeats the same
  command is stopped so the Lead changes tack.
- **Logged.** Every command goes into the run's `.worker/run-*.json`; the full raw output (prompts, every command's
  output) is in `.worker/run-*.log`, so nothing executes unseen.
- **Live view.** `tail -f .worker/live.log` in a second terminal shows every worker as it works (tools, commands,
  what it says, the check), one tagged line per step. Always on. The dashboard shows the same, uncut, as a card per
  worker (from `.worker/events.jsonl`).
- **agy** additionally gates commands through agy's own global allowlist; **Codex** workers run the binaries directly
  (they can't reach MCP, since their user config is stripped for safety).

## What happens when Claude hands out a job

1. Claude writes a short task: the goal, the in-scope target, the exact step, the one tool.
2. `delegate.py` adds the role's rules and the notes from `PROJECT.md`, and pastes in the files the worker needs.
3. It starts the worker with **only the tools its role allows**, in a sandbox: no touching anything outside the
   project, no git, no web, no reading secret files — and **no commands unless it is the executor**.
4. The worker does its piece and ends with a short report (the executor ends with **done** or **ask**).
5. Claude checks the summary (`files:`, `exec:`, the allowlist/loop flags), verifies the work, and writes the report.
   Raw scan output always goes through the cheap `recon-analyst` first, never straight to the Lead.

## Money, limits and privacy

| Tool | Costs | Limit |
|---|---|---|
| Claude | Your Claude plan | Plan limits; kept for planning, checking and running HexStrike |
| agy | Google AI Pro plan | Resets every 5 hours; ~20 worker jobs use 6-7% of a window |
| Codex | Your ChatGPT plan | The plan's Codex limits (shared with your own Codex use) |
| HexStrike | Free | Runs on the Kali VM |

- **Privacy, what leaves the VM:** the tools and scans run on the VM, but every worker task is sent to that
  worker's model provider: agy to **Google** (also for the Claude and gpt-oss models it offers), Codex to
  **OpenAI**, Claude workers and the Lead to **Anthropic**. A task holds what you wrote in it, the project notes
  from `PROJECT.md`, and every file given with `--include`. Researcher workers also send web searches (never a
  target or engagement name: `delegate.py` stops them) to the search engine their tool uses. Scan output, loot and
  findings only reach a provider when you put them in a task or include them.
- **What stays, and where:** `.worker/` keeps every full prompt, raw worker output and the dashboard's event log
  (owner-only, `chmod 700`; git-ignored). Delete `.worker/run-*` and `.worker/events.jsonl` to remove an
  engagement's history. `private: yes` stays on (only agy, Codex and Claude workers). Workers never get `.env`,
  keys or credentials, and `--task-file` / `--include` refuse those files.

## The files

| File / folder | What it is |
|---|---|
| `engagements/<name>/SCOPE.md` | **Authorisation and targets.** Per engagement, git-ignored. Every run reads it; nothing outside it is touched. |
| `engagements/<name>/GOAL.md` | **You write this:** what to test this engagement. Per engagement, git-ignored. |
| `engagements/` | Per-engagement data (scans, findings, loot, report, notes) + its GOAL/SCOPE. Git-ignored; see `engagements/README.md`. |
| `PROJECT.md` | Claude fills this in (privacy, check command, executor allowlist, worker notes). Lives at the root for `delegate.py`; copied from `PROJECT.example.md`, git-ignored. |
| `SETUP.md` | Made by `agent/check_setup.py`: what works on this VM (not committed). |
| `CLAUDE.md` | The rulebook Claude reads at the start of every session. |
| `agent/roles/` | The roles in use. `agent/bases/` | the core rules per base (incl. `executor.md`). |
| `agent/delegate.py` | Runs a worker. `agent/check_setup.py` checks your setup. |
| `agent/recon.py` | The recon pipeline (discover, scan, research, merge, status). Settings and scoring: `agent/recon.yaml`. |
| `agent/schemas/` | The JSON a worker must return (e.g. `host-research.json`). |
| `templates/finding.yaml` | The template for one finding. |
| `agent/MODELS.md` | Which model to pick per role, with ratings. `agent/LIMITS.md`: cost and limits per tool. |
| `agent/models.json` | The models, model families and harness rules `delegate.py` knows. |
| `agent/setup/` | How to install and sign in to each tool, including `hexstrike.md`. |
| `agent/notes/` | Measurements and lessons about the setup itself, one small note each. |
| `templates/` | Role template and note templates. |
| `.agents/agents/` | Trimmed tool sets for agy workers (incl. `w-executor`, the one with a command tool). |
| `.worker/` | Scratch space for tasks, results and logs (not committed), incl. `events.jsonl` for the dashboard. |
| `dashboard/` | The dashboard: a Rust web server + page (`get.sh` downloads it, `build.sh` builds it). See [dashboard/README.md](dashboard/README.md). |
| `.github/workflows/` | Builds the dashboard for Linux and attaches it to a GitHub Release on every `v*` tag. |

## Known weak spots

- Workers make mistakes; that's expected — Claude checks everything, and reviews any PoC before the executor runs it.
- Workers can't create folders and (except the executor) can't run commands; Claude does those parts.
- Codex executor workers can't reach MCP (user config is stripped), so HexStrike runs via the Lead or an agy executor.
- The exact agy terminal-tool id and MCP wiring depend on your agy build — confirm them against agy's docs before
  trusting an agy executor (see `.agents/agents/w-executor.md` and `agent/setup/hexstrike.md`).
- If a file called `AGENTS.md` or `GEMINI.md` is in the project, agy/Codex loads it into every worker. Don't add one.

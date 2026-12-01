---
name: engagement-loop
description: "The plan -> dispatch -> summarise -> loop routine for running an authorised engagement: executor tasks, recon-analyst triage, risk checks, findings and report. Use when about to dispatch an executor run, triage scan output, review an exploit PoC or write the report."
---

# Running the engagement

## Before a run
- Active engagement confirmed with the user; its SCOPE.md authorised (the session-start hook says if not).
- Write a 3-7 step plan into the task: what, which in-scope host, expected output, the ONE tool. One subtask per run.
- Read-only first. Destructive (exploit, write, brute force, DoS-like, persistence) waits for your review.

## Dispatch
- Scan / enumerate: `python agent/delegate.py --role executor --task-file .worker/tN.md` (the shell hook checks the
  authorisation and that every host/IP in the command is in SCOPE.md; `--files` is not needed for the executor).
  Put raw output in `engagements/<name>/scans/`.
- Network recon goes through `python agent/recon.py` (discover → scan → research → merge → status): see "Recon pipeline"
  below. It writes `hosts/<ip>/host.yaml` and the ranked `hosts/index.yaml`; you read those, never raw output.
- Other raw tool output: `--role recon-analyst` first (scribe, cheap), give it the file.
- CVEs: `host-researcher` (whole host, from `recon.py research`) or `cve-researcher` (a service list) look them up on
  the web themselves; never give them an IP or hostname. Check the top CVEs they return before acting.
- Split by tier from `recon.py status`: big fish with the user, medium/small to workers (CLAUDE.md), same PoC review for all.
- PoC: `exploit-builder` (builder) -> `security-reviewer` (needs `--after <builder run id>`) -> YOUR review of the
  code -> only then the executor runs it. Risk = high.
- On `ask` from the executor: answer, or ask the user to widen SCOPE.md. Never let it spin.
- `exec:` in the summary: off-allowlist (exit 4), over budget or loop = change tack, don't re-dispatch.

## After
- One YAML per confirmed finding in `engagements/<name>/findings/` (`finding-scribe` fills `templates/finding.yaml`;
  you check it); loot in `loot/`; both stay local.
- `report-scribe` writes `engagements/<name>/report/`. A reusable, non-sensitive lesson about the setup -> `agent/notes/`.
- A new host found on the way is NOT in scope: tell the user, let them add it to SCOPE.md, then continue.

## Recon pipeline (scan -> hosts -> research -> rank -> split the work)
Needs SCOPE level 2 (scan) or higher: discover and scan are active (recon.py warns at level 1). You never read raw
scan output. `agent/recon.py` (settings and scoring in `agent/recon.yaml`) does the mechanical part:
1. `python agent/recon.py discover` → nmap host discovery on every SCOPE.md target; raw output in
   `engagements/<name>/scans/`; one `hosts/<ip>/host.yaml` per live in-scope host. Hosts outside SCOPE.md are listed
   under `out_of_scope` in `hosts/index.yaml` and never scanned: tell the user.
2. `python agent/recon.py scan` → one full port/version/vulners scan per host, `parallel` at a time; searchsploit
   per service; CVEs only from tool output. (`all` = discover + scan. `import FILE.xml` = an nmap XML you ran.)
3. `python agent/recon.py research` → one task per scanned host (labels like `host-03`, never IPs) + the
   `delegate.py --role host-researcher ... --schema agent/schemas/host-research.json` commands. Run them in the
   background (the worker cap queues them), then `python agent/recon.py merge <label> <run id>` for each: the result
   goes into `host.yaml`; CVEs without a source are dropped.
4. `python agent/recon.py status` → the ranked table. The score is a formula (worst CVSS, public exploit, CISA KEV,
   services, role such as domain controller, the researcher's value); tiers in `recon.yaml`.
5. Split the work by tier:
   - **big fish**: you and the user together, step by step.
   - **medium**: the strongest workers: `codex:gpt-6-astra:high` / agy Opus (exploit-builder, security-reviewer).
   - **small**: agy Opus/Sonnet or Gemini Flash; claude mode: Sonnet.
   Every exploit PoC still gets `security-reviewer` AND your own review before the executor runs it, whatever the tier.
6. Each confirmed finding → `finding-scribe` fills a copy of `templates/finding.yaml` in `findings/`; you check it.

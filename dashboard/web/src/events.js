// Worker runs, built from the lines delegate.py writes to .worker/events.jsonl.
import { useEffect, useRef, useState } from 'react'

export const GENERAL = 'general'

function statusOf(run) {
  if (run.end) return run.end.code === 0 ? 'ok' : run.end.code === 4 ? 'blocked' : 'failed'
  if (run.stopped) return 'stopping'
  if (run.waiting) return 'waiting'
  return 'running'
}

export function useRuns() {
  const runs = useRef(new Map())
  const [version, setVersion] = useState(0)
  const [connected, setConnected] = useState(false)

  useEffect(() => {
    let ws, timer, frame = 0, dead = false, lastSeq = 0
    const bump = () => { if (!frame) frame = requestAnimationFrame(() => { frame = 0; setVersion(v => v + 1) }) }
    const add = (e) => {
      if (e.seq) {   // numbered by the server: never apply the same event twice
        if (e.seq <= lastSeq) return
        lastSeq = e.seq
      }
      let r = runs.current.get(e.run)
      if (!r) {
        r = { id: e.run, eng: e.eng, role: e.role, who: e.who, first: e.ts, events: [], begin: null, end: null }
        runs.current.set(e.run, r)
      }
      r.last = e.ts
      if (e.role) r.role = e.role
      if (e.who && e.who !== 'delegate') r.who = e.who
      if (e.kind === 'begin') { r.begin = e; r.first = e.ts }
      else if (e.kind === 'end') r.end = e
      else {
        if (e.kind === 'waiting') r.waiting = true
        if (e.kind === 'start' || e.kind === 'started') r.waiting = false
        if (e.kind === 'stop') r.stopped = true
        r.events.push(e)
      }
      r.status = statusOf(r)
    }
    const connect = () => {
      ws = new WebSocket((location.protocol === 'https:' ? 'wss://' : 'ws://') + location.host + '/ws/events')
      ws.onopen = () => { runs.current.clear(); lastSeq = 0; setConnected(true); bump() }   // the server replays everything
      ws.onmessage = (m) => {
        for (const line of String(m.data).split('\n')) {
          try { add(JSON.parse(line)) } catch { /* skip */ }
        }
        bump()
      }
      ws.onclose = () => { setConnected(false); if (!dead) timer = setTimeout(connect, 2000) }
    }
    connect()
    return () => { dead = true; clearTimeout(timer); ws && ws.close() }
  }, [])

  return { runs: runs.current, version, connected }
}

export function runsForTab(runs, tab) {
  const eng = tab === GENERAL ? 'unassigned' : tab
  return [...runs.values()].filter(r => r.eng === eng).sort((a, b) => a.first - b.first)
}

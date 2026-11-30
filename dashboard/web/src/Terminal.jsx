// One Claude terminal per tab. The server keeps it running; this only shows it and types into it.
import { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { Terminal as XTerm } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'

function Terminal({ tab }) {
  const box = useRef(null)
  const api = useRef({})
  const [state, setState] = useState('connecting')
  const [msg, setMsg] = useState('')

  useEffect(() => {
    const term = new XTerm({
      cursorBlink: true, fontSize: 13, scrollback: 10000, allowProposedApi: true,
      fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
      theme: { background: '#0d1117', foreground: '#e6edf3', cursor: '#7ee787', selectionBackground: '#264f78' },
    })
    const fit = new FitAddon()
    term.loadAddon(fit)
    term.open(box.current)
    let ws, timer, dead = false
    const send = (o) => { if (!ws || ws.readyState !== 1) return false; ws.send(JSON.stringify(o)); return true }
    const resize = () => {
      if (!box.current || box.current.offsetParent === null) return
      try { fit.fit() } catch { return }
      send({ t: 'resize', cols: term.cols, rows: term.rows })
    }
    const connect = () => {
      ws = new WebSocket((location.protocol === 'https:' ? 'wss://' : 'ws://') + location.host + '/ws/term/' + encodeURIComponent(tab))
      ws.binaryType = 'arraybuffer'
      ws.onopen = () => { setState('live'); resize() }
      ws.onmessage = (m) => {
        if (typeof m.data === 'string') {
          const o = JSON.parse(m.data)
          if (o.t === 'reset') term.reset()
          if (o.t === 'error') { term.write('\r\n\x1b[31m' + o.msg + '\x1b[0m\r\n'); setState('error') }
        } else term.write(new Uint8Array(m.data))
      }
      ws.onclose = () => { setState('reconnecting'); if (!dead) timer = setTimeout(connect, 2000) }
    }
    connect()
    const d = term.onData(data => { resize(); send({ t: 'in', d: data }) })
    const ro = new ResizeObserver(() => resize())
    ro.observe(box.current)
    api.current = { send, resize, focus: () => term.focus() }
    return () => { dead = true; clearTimeout(timer); d.dispose(); ro.disconnect(); ws && ws.close(); term.dispose() }
  }, [tab])


  const sendLine = (e) => {
    e.preventDefault()
    if (!msg || state !== 'live') return   // not connected: keep the draft, nothing is lost
    if (!api.current.send({ t: 'in', d: msg })) return
    setTimeout(() => api.current.send({ t: 'in', d: '\r' }), 50)
    setMsg('')
  }

  return (
    <div className="term">
      <div className="term-bar">
        <span className={'dot ' + state} /> <span className="muted">{state}</span>
        <span className="spacer" />
        <button onClick={() => api.current.send({ t: 'in', d: '\x1b' })} title="Send Esc">Esc</button>
        <button onClick={() => { if (confirm('Restart Claude in this tab? The running session ends.')) api.current.send({ t: 'restart' }) }}>Restart</button>
      </div>
      <div className="term-box" ref={box} onMouseDown={() => setTimeout(() => api.current.focus?.(), 0)} />
      <form className="term-input" onSubmit={sendLine}>
        <input value={msg} onChange={e => setMsg(e.target.value)} placeholder="Message Claude (handy on a phone)…" />
        <button type="submit" disabled={state !== 'live'} title={state !== 'live' ? 'not connected: your text is kept' : ''}>Send</button>
      </form>
    </div>
  )
}

// One terminal per tab, created the first time its tab is shown (that starts Claude on the server) and kept alive
// afterwards: switching tabs just moves its element, so the session never reconnects.
const terminals = new Map()
function getTerminal(tab) {
  if (!terminals.has(tab)) {
    const el = document.createElement('div')
    el.className = 'term-host'
    createRoot(el).render(<Terminal tab={tab} />)
    terminals.set(tab, el)
  }
  return terminals.get(tab)
}

/** Where a tab's terminal is shown: on the Claude node. */
export function TermSlot({ tab, className = '' }) {
  const slot = useRef(null)
  useEffect(() => {
    const el = getTerminal(tab), s = slot.current
    s.appendChild(el)
    return () => { if (el.parentNode === s) s.removeChild(el) }
  }, [tab])
  return <div ref={slot} className={'term-slot ' + className} />
}

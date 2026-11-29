// Finished workers: they leave the canvas a little while after they end and are listed here, newest first.
function dur(r) { return Math.max(0, Math.round(r.end.ts - r.first)) + 's' }
function when(ts) {
  const d = new Date(ts * 1000)
  return d.toDateString() === new Date().toDateString() ? d.toLocaleTimeString() : d.toLocaleString()
}

export default function History({ runs, open, close }) {
  return (
    <div className="history">
      <div className="history-head">
        <b>History</b> <span className="muted">· {runs.length} finished</span>
        <span className="spacer" /><button onClick={close}>Close</button>
      </div>
      <div className="history-list">
        {runs.length === 0 && <div className="muted" style={{ padding: 12 }}>No finished workers on this tab yet.</div>}
        {runs.map(r => (
          <div key={r.id} className={'hist-item status-' + r.status} onClick={() => open(r, 'output')}>
            <div className="hist-top">
              <span className={'pill ' + r.status}>{r.status}</span>
              <b>{r.role || 'worker'}</b> <span className="muted">#{r.id}</span>
              <span className="spacer" /><span className="muted small">{dur(r)}</span>
            </div>
            <div className="muted small">{r.who || '?'} · {when(r.end.ts)}</div>
            {(r.end.text || r.end.error) && <div className="hist-report">{(r.end.error || r.end.text).split('\n')[0]}</div>}
            <div className="hist-actions">
              <button onClick={e => { e.stopPropagation(); open(r, 'input') }}>Input</button>
              <button onClick={e => { e.stopPropagation(); open(r, 'output') }}>Full output</button>
            </div>
          </div>
        ))}
      </div>
    </div>
  )
}

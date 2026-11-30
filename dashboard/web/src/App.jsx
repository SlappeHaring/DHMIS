import { useCallback, useEffect, useState } from 'react'
import Canvas, { Stream } from './Canvas.jsx'
import History from './History.jsx'
import Files from './Files.jsx'

const KEEP_SECONDS = 30   // a finished worker stays on the canvas this long, then moves to History
import { GENERAL, runsForTab, useRuns } from './events.js'

function Modal({ run, what, close }) {
  const [prompt, setPrompt] = useState('loading…')
  useEffect(() => {
    if (what !== 'input') return
    fetch('/api/prompt/' + run.id).then(r => r.text()).then(setPrompt).catch(() => setPrompt('could not load'))
  }, [run, what])
  return (
    <div className="modal-bg" onClick={close}>
      <div className="modal" onClick={e => e.stopPropagation()}>
        <div className="modal-head">
          <b>{run.role} #{run.id}</b> <span className="muted">· {run.who} · {what === 'input' ? 'input' : 'full output'}</span>
          <span className="spacer" /><button onClick={close}>Close</button>
        </div>
        {what === 'input' ? (
          <div className="modal-body">
            <h4>What the Lead asked</h4>
            <pre>{run.begin?.text || '(not recorded)'}</pre>
            {run.begin?.files?.length ? <p className="muted">May change: {run.begin.files.join(', ')}</p> : null}
            <h4>Full prompt the worker got (rules included)</h4>
            <pre>{prompt}</pre>
          </div>
        ) : (
          <div className="modal-body"><Stream run={run} /></div>
        )}
      </div>
    </div>
  )
}

export default function App() {
  const [tabs, setTabs] = useState([{ id: GENERAL, name: 'general' }])
  const [tab, setTab] = useState(() => localStorage.getItem('dhmis.tab') || GENERAL)
  const [modal, setModal] = useState(null)
  const [panel, setPanel] = useState(null)   // 'history' | 'files' | null: one side panel at a time
  const [filesDirty, setFilesDirty] = useState(false)
  const [now, setNow] = useState(() => Date.now() / 1000)
  useEffect(() => { const t = setInterval(() => setNow(Date.now() / 1000), 2000); return () => clearInterval(t) }, [])
  const { runs, version, connected } = useRuns()

  useEffect(() => {
    const load = () => fetch('/api/tabs').then(r => r.json()).then(j => setTabs(j.tabs)).catch(() => {})
    load()
    const t = setInterval(load, 5000)
    return () => clearInterval(t)
  }, [])

  const pick = (id) => {
    if (id === tab) return
    if (filesDirty && !confirm('You have unsaved changes in the Files panel. Throw them away?')) return
    setTab(id); localStorage.setItem('dhmis.tab', id)
  }
  const open = useCallback((run, what) => setModal({ run, what }), [])
  const tabRuns = runsForTab(runs, tab)
  const onCanvas = tabRuns.filter(r => !r.end || now - r.end.ts < KEEP_SECONDS)
  const history = tabRuns.filter(r => r.end && now - r.end.ts >= KEEP_SECONDS).reverse()
  const isEng = tabs.some(t => t.id === tab && t.engagement)
  const toggle = (p) => {
    if (panel === 'files' && filesDirty && !confirm('You have unsaved changes in the Files panel. Throw them away?')) return
    setPanel(v => v === p ? null : p)
  }
  const busy = (id) => runsForTab(runs, id).filter(r => !r.end).length

  return (
    <div className="app">
      <header>
        <span className="brand">DHMIS</span>
        <nav className="tabs">
          {tabs.map(t => (
            <button key={t.id} className={'tab' + (t.id === tab ? ' active' : '')} onClick={() => pick(t.id)}>
              {t.name}{busy(t.id) ? <span className="badge">{busy(t.id)}</span> : null}
            </button>
          ))}
        </nav>
        <span className="spacer" />
        <span className={'dot ' + (connected ? 'live' : 'reconnecting')} title="event stream" />
        {isEng && <button className={panel === 'files' ? 'on' : ''} onClick={() => toggle('files')}>Files</button>}
        <button className={panel === 'history' ? 'on' : ''} onClick={() => toggle('history')}>History{history.length ? ' (' + history.length + ')' : ''}</button>
      </header>
      <main>
        <div className="canvas-wrap">
          <Canvas tab={tab} runs={onCanvas} version={version + ':' + onCanvas.length} open={open} historyCount={history.length} />
          {panel === 'history' && <History runs={history} open={open} close={() => setPanel(null)} />}
          {panel === 'files' && isEng && <Files key={tab} tab={tab} close={() => setPanel(null)} setDirty={setFilesDirty} />}
        </div>
      </main>
      {modal && <Modal {...modal} run={runs.get(modal.run.id) || modal.run} close={() => setModal(null)} />}
    </div>
  )
}

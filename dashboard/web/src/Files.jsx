// The Files panel: every file in engagements/<tab>/, and a plain editor for the text ones.
// Saving sends a hash of what you started from: if Claude (or anyone) changed the file meanwhile, you get to choose.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'

const api = (tab) => '/api/file/' + encodeURIComponent(tab)
const fmtSize = (n) => n < 1024 ? n + ' B' : n < 1048576 ? (n / 1024).toFixed(1) + ' KB' : (n / 1048576).toFixed(1) + ' MB'

// Flat list -> nested tree, folders first, alphabetical.
function buildTree(files) {
  const root = { children: {} }
  for (const f of files) {
    const parts = f.path.split('/')
    let node = root
    parts.forEach((p, i) => {
      node.children[p] ??= { name: p, path: parts.slice(0, i + 1).join('/'), children: {}, kind: 'dir' }
      node = node.children[p]
      if (i === parts.length - 1) Object.assign(node, { kind: f.kind, size: f.size })
    })
  }
  return root
}
const sorted = (node) => Object.values(node.children).sort((a, b) =>
  (a.kind === 'dir') === (b.kind === 'dir') ? a.name.localeCompare(b.name) : a.kind === 'dir' ? -1 : 1)

function Tree({ node, depth, open, toggle, current, pick }) {
  return sorted(node).map(n => (
    <div key={n.path}>
      <div className={'tree-row' + (n.path === current ? ' active' : '') + (n.kind === 'link' ? ' muted' : '')}
        style={{ paddingLeft: 6 + depth * 14 }}
        role="treeitem" tabIndex={n.kind === 'link' ? -1 : 0}
        aria-expanded={n.kind === 'dir' ? open.has(n.path) : undefined} aria-selected={n.path === current}
        onClick={() => n.kind === 'dir' ? toggle(n.path) : n.kind === 'file' && pick(n.path)}
        onKeyDown={e => {   // keyboard: Enter / Space open a file or a folder, arrows open and close folders
          if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); n.kind === 'dir' ? toggle(n.path) : n.kind === 'file' && pick(n.path) }
          if (n.kind === 'dir' && ((e.key === 'ArrowRight' && !open.has(n.path)) || (e.key === 'ArrowLeft' && open.has(n.path)))) { e.preventDefault(); toggle(n.path) }
        }}
        title={n.kind === 'link' ? 'symlink: not opened' : n.path}>
        <span className="tree-icon">{n.kind === 'dir' ? (open.has(n.path) ? '▾' : '▸') : n.kind === 'link' ? '↪' : '·'}</span>
        <span className="tree-name">{n.name}</span>
        {n.kind === 'file' && <span className="muted small">{fmtSize(n.size)}</span>}
      </div>
      {n.kind === 'dir' && open.has(n.path) && <Tree node={n} depth={depth + 1} open={open} toggle={toggle} current={current} pick={pick} />}
    </div>
  ))
}

export default function Files({ tab, close, setDirty }) {
  const [files, setFiles] = useState([])
  const [cut, setCut] = useState(false)
  const [open, setOpen] = useState(() => new Set(['findings', 'notes', 'report']))
  const [path, setPath] = useState(null)       // the open file
  const [doc, setDoc] = useState(null)         // { editable, text, hash, crlf, why, isNew }
  const [text, setText] = useState('')
  const [status, setStatus] = useState('')
  const [conflict, setConflict] = useState(null)
  const [listErr, setListErr] = useState('')
  const dirty = doc?.editable && text !== doc.text
  // The latest values, for answers that arrive later: a reply is only used if it is still about the open file
  // and nothing was typed since it was asked for.
  const live = useRef({})
  live.current = { path, doc, text, dirty }
  const pickSeq = useRef(0)
  const escaped = useRef(false)
  useEffect(() => { setDirty(!!dirty) }, [dirty, setDirty])
  useEffect(() => () => setDirty(false), [setDirty])

  const loadList = useCallback(() =>
    fetch('/api/files/' + encodeURIComponent(tab)).then(async r => {
      const j = await r.json().catch(() => ({}))
      if (!r.ok) throw new Error(j.error || r.statusText)
      setFiles(j.files || []); setCut(!!j.cut); setListErr('')
    }).catch(e => setListErr(e.message || 'could not list the folder')), [tab])
  useEffect(() => { loadList(); const t = setInterval(loadList, 4000); return () => clearInterval(t) }, [loadList])

  const read = (p) => fetch(api(tab) + '?path=' + encodeURIComponent(p)).then(async r => {
    const j = await r.json()
    if (!r.ok) throw new Error(j.error || r.statusText)
    // The textarea only knows \n: remember CRLF so saving doesn't rewrite every line ending.
    if (j.editable) { j.crlf = j.text.includes('\r\n'); j.text = j.text.replace(/\r\n/g, '\n') }
    return j
  })

  const pick = (p) => {
    if (p === path) return
    if (dirty && !confirm('You have unsaved changes in ' + path + '. Throw them away?')) return
    setStatus('loading…'); setConflict(null)
    const mine = ++pickSeq.current   // a slow answer for a file picked earlier must not replace this one
    read(p).then(j => { if (mine !== pickSeq.current) return; setPath(p); setDoc(j); setText(j.text ?? ''); setStatus('') })
      .catch(e => { if (mine === pickSeq.current) setStatus('could not open: ' + e.message) })
  }

  // Changed on disk while open (Claude writing a finding, say): reload it if you haven't typed anything.
  useEffect(() => {
    if (!path || doc?.isNew) return
    const asked = path
    const t = setInterval(() => {
      const before = live.current   // what the editor held when this check was sent
      read(asked).then(j => {
        const now = live.current
        if (now.path !== asked || now.doc !== before.doc) return   // another file, or saved/reloaded meanwhile
        if (j.hash === now.doc?.hash) return
        // Typed anything since the check was sent (or before it)? Never replace the text: just warn.
        if (now.dirty || now.text !== before.text) setStatus('⚠ changed on disk too: saving will ask what to do')
        else { setDoc(j); setText(j.text ?? ''); setStatus('reloaded: changed on disk') }
      }).catch(() => { if (live.current.path === asked) setStatus('⚠ file is gone from disk (or unreadable)') })
    }, 3000)
    return () => clearInterval(t)
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [path, doc?.hash, doc?.isNew, tab])

  const save = async (force = false) => {
    if (!doc?.editable) return
    setStatus('saving…')
    const body = doc.crlf ? text.replace(/\n/g, '\r\n') : text
    const r = await fetch(api(tab), { method: 'PUT', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ path, text: body, base: doc.isNew ? null : doc.hash, force }) })
    const j = await r.json().catch(() => ({}))
    if (r.status === 409 && j.text !== undefined) { setConflict(j); setStatus(''); return }
    if (!r.ok) { setStatus('not saved: ' + (j.error || r.statusText)); return }
    setDoc({ ...doc, text, hash: j.hash, isNew: false }); setConflict(null)
    setStatus('saved ' + new Date().toLocaleTimeString()); loadList()
  }

  const newFile = () => {
    if (dirty && !confirm('You have unsaved changes in ' + path + '. Throw them away?')) return
    const dir = path && path.includes('/') ? path.slice(0, path.lastIndexOf('/') + 1) : 'notes/'
    const p = prompt('New file (path inside ' + tab + '/):', dir)
    if (!p || p.endsWith('/')) return
    if (files.some(f => f.path === p)) { pick(p); return }
    setPath(p); setDoc({ editable: true, text: '', hash: null, crlf: false, isNew: true }); setText(''); setConflict(null)
    setStatus('new file: not on disk until you save')
    const parts = p.split('/'); setOpen(o => { const n = new Set(o); parts.slice(0, -1).forEach((_, i) => n.add(parts.slice(0, i + 1).join('/'))); return n })
  }

  const tryClose = () => { if (!dirty || confirm('Close with unsaved changes?')) close() }
  const tree = useMemo(() => buildTree(files), [files])
  const toggle = (p) => setOpen(o => { const n = new Set(o); n.has(p) ? n.delete(p) : n.add(p); return n })

  return (
    <div className={'files' + (path ? ' has-file' : '')}>
      <div className="files-head">
        <b>Files</b> <span className="muted">· engagements/{tab}/</span>
        <span className="spacer" />
        <button onClick={newFile}>+ New file</button>
        <button onClick={tryClose}>Close</button>
      </div>
      <div className="files-body">
        <div className="files-tree">
          {listErr ? <div className="muted" style={{ padding: 10 }}>⚠ Can't list the folder: {listErr}</div>
            : files.length === 0 && <div className="muted" style={{ padding: 10 }}>Empty folder.</div>}
          <div role="tree" aria-label={'files in ' + tab}>
          <Tree node={tree} depth={0} open={open} toggle={toggle} current={path} pick={pick} />
          </div>
          {cut && <div className="muted small" style={{ padding: 8 }}>Only the first 5000 entries are listed.</div>}
        </div>
        <div className="files-edit">
          {!path ? <div className="muted" style={{ padding: 16 }}>Pick a file on the left.</div> : <>
            <div className="edit-bar">
              <button className="files-back" onClick={() => { if (!dirty || confirm('Throw away unsaved changes?')) { setPath(null); setDoc(null) } }}>←</button>
              <code className="edit-path">{path}</code>{dirty && <span className="unsaved" title="unsaved">●</span>}
              <span className="spacer" />
              <span className="muted small">{status}</span>
              {doc?.editable && <button disabled={!dirty && !doc.isNew} onClick={() => save()}>Save</button>}
            </div>
            {conflict && (
              conflict.deleted ? <div className="conflict">
                This file was deleted on disk since you opened it (Claude or a worker may have removed it).
                <button onClick={() => save(true)}>Save mine again (recreate it)</button>
                <button onClick={() => { setPath(null); setDoc(null); setText(''); setConflict(null); setStatus('') }}>Close it (lose mine)</button>
              </div> : <div className="conflict">
                This file changed on disk since you opened it (Claude or a worker may have written it).
                <button onClick={() => save(true)}>Overwrite with mine</button>
                <button onClick={() => { const t = conflict.text.replace(/\r\n/g, '\n'); setDoc({ ...doc, text: t, hash: conflict.hash }); setText(t); setConflict(null); setStatus('loaded the version on disk') }}>Load theirs (lose mine)</button>
              </div>
            )}
            {doc && !doc.editable ? <div className="muted" style={{ padding: 16 }}>Can't edit here: {doc.why} ({fmtSize(doc.size)}).</div> :
              <textarea className="editor" value={text} spellCheck={false} onChange={e => setText(e.target.value)}
                aria-label={'edit ' + path} title="Tab indents. To leave the editor with the keyboard: Esc, then Tab."
                onKeyDown={e => {
                  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') { e.preventDefault(); save() }
                  if (e.key === 'Escape') { escaped.current = true; return }
                  const leave = escaped.current
                  escaped.current = false
                  if (e.key === 'Tab' && !e.shiftKey && !leave) {   // Tab indents; after Esc it moves on as usual
                    e.preventDefault(); const t = e.currentTarget, s = t.selectionStart
                    t.setRangeText('  ', s, t.selectionEnd, 'end'); setText(t.value)
                  }
                }} />}
          </>}
        </div>
      </div>
    </div>
  )
}

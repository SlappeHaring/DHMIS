// The open canvas: Claude (the Lead) on the left, one card per worker run, wired to whoever started or checks it.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { ReactFlow, Background, Controls, MiniMap, Handle, Position, NodeResizer, applyNodeChanges } from '@xyflow/react'
import { TermSlot } from './Terminal.jsx'

const COL = 440, ROW = 400, CARD_W = 380
const LEAD_W = 960, LEAD_H = 620   // the Claude node's starting size (drag its edges to resize)
// Normal size: LEAD_W x LEAD_H, but never wider/taller than the screen (a phone gets a node it can read at 100%).
function leadSize(el) {
  const W = el?.clientWidth || window.innerWidth, H = el?.clientHeight || window.innerHeight - 50
  return [Math.min(LEAD_W, Math.round(W * 0.94)), Math.min(LEAD_H, Math.round(H * 0.85))]
}

const KIND_ICON = { run: '$', tool: '⚙', done: '✓', says: '›', thinks: '…', edit: '✎', web: '🌐', check: '☑',
  stop: '⛔', error: '!', waiting: '⏳', start: '▶', started: '▶', finished: '■', result: '=', turn: '·', info: '·' }

function fmtTime(ts) { return new Date(ts * 1000).toLocaleTimeString() }
function dur(r) { return Math.max(0, Math.round(((r.end ? r.end.ts : Date.now() / 1000) - r.first))) + 's' }

function Line({ e }) {
  return (
    <div className={'ev ev-' + e.kind}>
      <span className="ev-icon">{KIND_ICON[e.kind] || '·'}</span>
      <span className="ev-text">{e.kind === 'says' ? e.text : e.text.replace(/^(RUN|tool|done|check:|search|fetch)\s+/, '')}</span>
    </div>
  )
}

export function Stream({ run, follow = true }) {
  const ref = useRef(null)
  const stick = useRef(true)
  useEffect(() => { if (follow && stick.current && ref.current) ref.current.scrollTop = ref.current.scrollHeight })
  return (
    <div className="stream nowheel nodrag" ref={ref}
      onScroll={e => { const t = e.currentTarget; stick.current = t.scrollHeight - t.scrollTop - t.clientHeight < 40 }}>
      {run.events.map((e, i) => <Line key={i} e={e} />)}
      {run.end && run.end.text && <div className="ev ev-report"><b>Report</b><pre>{run.end.text}</pre></div>}
      {run.end && run.end.error && <div className="ev ev-error"><span className="ev-icon">!</span><span className="ev-text">{run.end.error}</span></div>}
    </div>
  )
}

function AgentNode({ data }) {
  const r = data.run
  return (
    <div className={'card status-' + r.status} style={{ width: CARD_W }}>
      <Handle type="target" position={Position.Left} />
      <div className="card-head">
        <div className="card-title">{r.role || 'worker'} <span className="muted">#{r.id}</span></div>
        <span className={'pill ' + r.status}>{r.status}</span>
      </div>
      <div className="card-sub muted">{r.who || '…'} · {r.begin?.base || ''} · {dur(r)}{r.end?.tokens?.output_tokens ? ' · out ' + r.end.tokens.output_tokens + ' tok' : ''}</div>
      <Stream run={r} />
      <div className="card-foot">
        <button className="nodrag" onClick={() => data.open(r, 'input')}>Input</button>
        <button className="nodrag" onClick={() => data.open(r, 'output')}>Full output</button>
        {r.end?.files_changed?.length ? <span className="muted small">{r.end.files_changed.length} file(s)</span> : null}
      </div>
      <Handle type="source" position={Position.Right} />
    </div>
  )
}

function LeadNode({ data, selected }) {
  return (
    <div className="card lead">
      <NodeResizer minWidth={420} minHeight={280} isVisible={selected} lineClassName="lead-resize" handleClassName="lead-handle" />
      <div className="card-head lead-head">
        <div className="card-title">Claude · Lead <span className="pill lead">{data.tab}</span></div>
        <span className="muted small">{data.running} running · {data.done} done</span>
        <button className="nodrag" title={data.big ? 'Normal size' : 'Make big'} onClick={data.toggleBig}>{data.big ? '⤡' : '⤢'}</button>
      </div>
      <TermSlot tab={data.tab} className="nodrag nowheel nopan" />
      <Handle type="source" position={Position.Right} />
    </div>
  )
}

const nodeTypes = { agent: AgentNode, lead: LeadNode }

export default function Canvas({ tab, runs, version, open, historyCount = 0 }) {
  const moved = useRef({})   // positions the user dragged, per tab
  const [rfNodes, setRfNodes] = useState([])
  const flow = useRef(null)      // the React Flow instance, to zoom to the Claude node
  const box = useRef(null)
  const [big, setBig] = useState(false)
  const rfLeadWidth = useRef(0)
  useEffect(() => { rfLeadWidth.current = rfNodes.find(n => n.id === 'lead')?.width || 0 }, [rfNodes])
  // "Big": the Claude node grows to most of the visible canvas (not fullscreen: the canvas edge stays visible);
  // the view zooms to it at 100%. Again: back to the normal size.
  const toggleBig = useCallback(() => {
    const el = box.current
    const [nw, nh] = leadSize(el)
    const narrow = el.clientWidth < 800
    const w = big ? nw : Math.max(nw, Math.round(el.clientWidth * (narrow ? 0.94 : 0.82)))
    const h = big ? nh : Math.max(nh, Math.round(el.clientHeight * (narrow ? 0.9 : 0.82)))
    setRfNodes(ns => {
      const lead = ns.find(n => n.id === 'lead')
      const dx = w - (lead?.width ?? nw)   // push the worker cards aside so the big node doesn't cover them
      return ns.map(n => n.id === 'lead' ? { ...n, width: w, height: h } : { ...n, position: { x: n.position.x + dx, y: n.position.y } })
    })
    setBig(!big)
    setTimeout(() => flow.current?.fitView({ nodes: [{ id: 'lead' }], padding: 0.08, maxZoom: 1, duration: 300 }), 50)
  }, [big])

  const { nodes, edges } = useMemo(() => {
    const byId = new Map(runs.map(r => [r.id, r]))
    const depth = new Map()
    const depthOf = (r, seen = new Set()) => {
      if (depth.has(r.id)) return depth.get(r.id)
      const p = r.begin?.after && byId.get(r.begin.after)
      const d = p && !seen.has(p.id) ? depthOf(p, seen.add(r.id)) + 1 : 1
      depth.set(r.id, d)
      return d
    }
    const perCol = {}
    const leadWidth = rfLeadWidth.current || leadSize(box.current)[0]   // new cards go right of the node's current size
    const pos = moved.current[tab] || {}
    const nodes = [{
      id: 'lead', type: 'lead', position: pos.lead || { x: 0, y: 0 }, width: leadSize(box.current)[0], height: leadSize(box.current)[1], dragHandle: '.lead-head',
      data: { tab, running: runs.filter(r => !r.end).length, done: runs.filter(r => r.end).length, big, toggleBig },
    }]
    const edges = []
    for (const r of runs) {
      const d = depthOf(r)
      const i = perCol[d] = (perCol[d] ?? -1) + 1
      nodes.push({ id: r.id, type: 'agent', position: pos[r.id] || { x: leadWidth + 80 + (d - 1) * COL, y: i * ROW }, data: { run: r, open } })
      const from = r.begin?.after && byId.has(r.begin.after) ? r.begin.after : 'lead'
      edges.push({ id: from + '-' + r.id, source: from, target: r.id, animated: !r.end,
        className: 'edge-' + r.status, label: from === 'lead' ? undefined : 'checks' })
    }
    return { nodes, edges }
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab, runs, version, open, big, toggleBig])

  // React Flow owns the node list (sizes, selection, dragging); new data is merged in, positions are kept.
  useEffect(() => {
    setRfNodes(prev => {
      const old = new Map(prev.map(n => [n.id, n]))
      return nodes.map(n => { const p = old.get(n.id); return p && p.type === n.type ? { ...p, data: n.data } : n })   // keeps size + position
    })
  }, [nodes])

  const onNodesChange = useCallback((changes) => {
    setRfNodes(ns => applyNodeChanges(changes, ns))
    const pos = { ...(moved.current[tab] || {}) }
    for (const c of changes) if (c.type === 'position' && c.position) pos[c.id] = c.position
    moved.current[tab] = pos
  }, [tab])

  return (
    <div className="canvas" ref={box}>
      <ReactFlow key={tab} nodes={rfNodes} edges={edges} nodeTypes={nodeTypes} onNodesChange={onNodesChange} deleteKeyCode={null} onInit={i => { flow.current = i }}
        fitView fitViewOptions={{ nodes: [{ id: 'lead' }], padding: 0.05, maxZoom: 1 }} minZoom={0.1} proOptions={{ hideAttribution: true }} colorMode="dark">
        <Background gap={24} />
        <Controls />
        <MiniMap pannable zoomable nodeStrokeWidth={3} />
      </ReactFlow>
    </div>
  )
}

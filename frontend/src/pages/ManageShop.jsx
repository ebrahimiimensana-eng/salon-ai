import { useCallback, useEffect, useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { get, post, patch, put, del, money, DAYS } from '../api'
import { Alert, Section, useAction } from '../ui.jsx'
import { ApptList } from './Dashboard.jsx'

export default function ManageShop() {
  const { id } = useParams()
  const nav = useNavigate()
  const [shop, setShop] = useState(null)
  const [role, setRole] = useState(null)
  const { error, run } = useAction()

  const load = useCallback(async () => {
    const [s, mine] = await Promise.all([get(`/shops/${id}`), get('/shops/mine')])
    setShop(s)
    setRole(mine.find((m) => m.id === id)?.role || null)
  }, [id])
  useEffect(() => { run(load) }, [load])

  if (!shop) return <Alert error={error} />
  if (!role) return <Alert error={new Error('You are not a member of this shop.')} />
  const isMgr = role === 'OWNER' || role === 'MANAGER'
  const status = (verb) => run(async () => { setShop(await post(`/shops/${id}/${verb}`)) })
  const remove = () => {
    if (!confirm('Delete this shop? Upcoming bookings will be canceled.')) return
    run(async () => { await del(`/shops/${id}`); nav('/dashboard') })
  }

  return (
    <>
      <div className="row between">
        <h1>{shop.name} <span className={`badge ${shop.status.toLowerCase()}`}>{shop.status}</span></h1>
        <Link to={`/s/${shop.slug}`}>Public page →</Link>
      </div>
      <Alert error={error} />
      {isMgr && (
        <div className="row">
          {(shop.status === 'DRAFT' || shop.status === 'SUSPENDED') && <button onClick={() => status('activate')}>Activate shop</button>}
          {shop.status === 'ACTIVE' && <button className="secondary" onClick={() => status('suspend')}>Suspend</button>}
          {role === 'OWNER' && shop.status !== 'CLOSED' && <button className="secondary" onClick={() => status('close')}>Close permanently</button>}
          {role === 'OWNER' && <button className="danger" onClick={remove}>Delete shop</button>}
        </div>
      )}
      {shop.status === 'DRAFT' && <p className="muted">A new shop is hidden until you add opening hours, a service and a barber, then activate it.</p>}
      <Appointments id={id} />
      {isMgr && <Info shop={shop} onSaved={setShop} />}
      <Hours id={id} editable={isMgr} />
      <Services id={id} editable={isMgr} />
      <Barbers id={id} editable={isMgr} />
      {isMgr && <Seats id={id} />}
      <Team id={id} role={role} />
    </>
  )
}

function Appointments({ id }) {
  const [items, setItems] = useState(null)
  const { error, run } = useAction()
  const load = useCallback(async () => setItems(await get(`/shops/${id}/appointments`)), [id])
  useEffect(() => { run(load) }, [load])
  const cancel = (a) => run(async () => { await post(`/appointments/${a}/cancel`); await load() })
  return <Section title="Upcoming appointments"><Alert error={error} /><ApptList items={items} onCancel={cancel} showCustomer /></Section>
}

function Info({ shop, onSaved }) {
  const fields = [['name', 'Name'], ['description', 'Description'], ['phoneNumber', 'Phone'], ['email', 'Email'], ['website', 'Website'], ['addressLine1', 'Address'], ['city', 'City'], ['countryCode', 'Country (2 letters)']]
  const [f, setF] = useState(() => Object.fromEntries(fields.map(([k]) => [k, shop[k] || ''])))
  const [ok, setOk] = useState('')
  const { error, run } = useAction()
  const save = (e) => {
    e.preventDefault()
    run(async () => {
      const body = Object.fromEntries(Object.entries(f).filter(([, v]) => v !== ''))
      onSaved(await patch(`/shops/${shop.id}`, body)); setOk('Saved'); setTimeout(() => setOk(''), 2000)
    })
  }
  return (
    <Section title="Shop details">
      <form onSubmit={save} className="stack two">
        {fields.map(([k, l]) => <label key={k}>{l}<input value={f[k]} onChange={(e) => setF({ ...f, [k]: e.target.value })} /></label>)}
        <div><button>Save</button></div>
      </form>
      <Alert error={error} ok={ok} />
    </Section>
  )
}

function Hours({ id, editable }) {
  const [rows, setRows] = useState(null)
  const [ok, setOk] = useState('')
  const { error, run } = useAction()
  useEffect(() => { run(async () => setRows(await get(`/shops/${id}/hours`))) }, [id])
  if (!rows) return <Alert error={error} />
  const set = (i, k, v) => setRows(rows.map((r, j) => (j === i ? { ...r, [k]: v } : r)))
  const save = () => run(async () => { setRows(await put(`/shops/${id}/hours`, rows)); setOk('Saved'); setTimeout(() => setOk(''), 2000) })
  const weekdays = () => setRows([...rows.filter((r) => r.dayOfWeek > 5), ...[1, 2, 3, 4, 5].map((d) => ({ dayOfWeek: d, opensAt: '09:00', closesAt: '18:00' }))])
  return (
    <Section title="Opening hours" actions={editable && <button className="small secondary" onClick={weekdays}>Fill Mon–Fri 9–18</button>}>
      {rows.length === 0 && <p className="muted">No hours set, so nobody can book yet.</p>}
      {rows.map((r, i) => (
        <div key={i} className="row">
          <select disabled={!editable} value={r.dayOfWeek} onChange={(e) => set(i, 'dayOfWeek', Number(e.target.value))}>{DAYS.map((d, n) => <option key={d} value={n + 1}>{d}</option>)}</select>
          <input type="time" disabled={!editable} value={r.opensAt} onChange={(e) => set(i, 'opensAt', e.target.value)} />
          <span>to</span>
          <input type="time" disabled={!editable} value={r.closesAt} onChange={(e) => set(i, 'closesAt', e.target.value)} />
          {editable && <button className="small danger" onClick={() => setRows(rows.filter((_, j) => j !== i))}>Remove</button>}
        </div>
      ))}
      {editable && <div className="row"><button className="secondary" onClick={() => setRows([...rows, { dayOfWeek: 1, opensAt: '09:00', closesAt: '17:00' }])}>Add window</button><button onClick={save}>Save hours</button></div>}
      <Alert error={error} ok={ok} />
    </Section>
  )
}

function Services({ id, editable }) {
  const [list, setList] = useState(null)
  const [f, setF] = useState({ name: '', durationMinutes: 30, price: '' })
  const { error, run } = useAction()
  const load = useCallback(async () => setList(await get(`/shops/${id}/services`)), [id])
  useEffect(() => { run(load) }, [load])
  const add = (e) => {
    e.preventDefault()
    run(async () => {
      await post(`/shops/${id}/services`, { name: f.name, durationMinutes: Number(f.durationMinutes), priceCents: Math.round(Number(f.price) * 100) })
      setF({ name: '', durationMinutes: 30, price: '' }); await load()
    })
  }
  const remove = (sid) => run(async () => { await del(`/shops/${id}/services/${sid}`); await load() })
  return (
    <Section title="Services">
      {list?.map((s) => <div key={s.id} className="row between"><span>{s.name} · {s.durationMinutes} min · {money(s.priceCents)}</span>{editable && <button className="small danger" onClick={() => remove(s.id)}>Remove</button>}</div>)}
      {editable && (
        <form onSubmit={add} className="row">
          <input required placeholder="Haircut" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
          <input required type="number" min="5" max="480" step="5" title="Minutes" value={f.durationMinutes} onChange={(e) => setF({ ...f, durationMinutes: e.target.value })} />
          <input required type="number" min="0" step="0.01" placeholder="Price" value={f.price} onChange={(e) => setF({ ...f, price: e.target.value })} />
          <button>Add</button>
        </form>
      )}
      <Alert error={error} />
    </Section>
  )
}

function Barbers({ id, editable }) {
  const [list, setList] = useState(null)
  const [seats, setSeats] = useState([])
  const [listed, setListed] = useState([])
  const [ghost, setGhost] = useState({ name: '', email: '', seatId: '' })
  const [invite, setInvite] = useState('')
  const { error, run } = useAction()
  const load = useCallback(async () => {
    setList(await get(`/shops/${id}/barbers`))
    if (editable) { setSeats(await get(`/shops/${id}/seats`)); setListed(await get('/profiles/barbers')) }
  }, [id, editable])
  useEffect(() => { run(load) }, [load])
  const addGhost = (e) => { e.preventDefault(); run(async () => { await post(`/shops/${id}/barbers/ghost`, { name: ghost.name, email: ghost.email, seatId: ghost.seatId || null }); setGhost({ name: '', email: '', seatId: '' }); await load() }) }
  const send = (e) => { e.preventDefault(); run(async () => { await post(`/shops/${id}/barbers/invite`, { barberId: invite }); setInvite(''); alert('Invitation sent') }) }
  const remove = (b) => run(async () => { await del(`/shops/${id}/barbers/${b}`); await load() })
  const candidates = listed.filter((l) => !list?.some((b) => b.id === l.id))
  return (
    <Section title="Barbers">
      {list?.length === 0 && <p className="muted">No barbers yet. Add one below.</p>}
      {list?.map((b) => <div key={b.id} className="row between"><span>{b.displayName} {!b.claimed && <span className="badge">unclaimed</span>} <span className="muted">{b.seat ? `· ${b.seat}` : ''}</span></span>{editable && <button className="small danger" onClick={() => remove(b.id)}>Remove</button>}</div>)}
      {editable && (
        <>
          <h4>Add a barber who has no account yet</h4>
          <form onSubmit={addGhost} className="row">
            <input required placeholder="Name" value={ghost.name} onChange={(e) => setGhost({ ...ghost, name: e.target.value })} />
            <input required type="email" placeholder="Email" value={ghost.email} onChange={(e) => setGhost({ ...ghost, email: e.target.value })} />
            <select value={ghost.seatId} onChange={(e) => setGhost({ ...ghost, seatId: e.target.value })}><option value="">No seat</option>{seats.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}</select>
            <button>Add</button>
          </form>
          <p className="muted small">They can claim the profile later by signing in with that email.</p>
          <h4>Invite an existing barber</h4>
          <form onSubmit={send} className="row">
            <select required value={invite} onChange={(e) => setInvite(e.target.value)}><option value="">Choose a listed barber…</option>{candidates.map((c) => <option key={c.id} value={c.id}>{c.displayName}</option>)}</select>
            <button>Send invitation</button>
          </form>
        </>
      )}
      <Alert error={error} />
    </Section>
  )
}

function Seats({ id }) {
  const [list, setList] = useState(null)
  const [name, setName] = useState('')
  const { error, run } = useAction()
  const load = useCallback(async () => setList(await get(`/shops/${id}/seats`)), [id])
  useEffect(() => { run(load) }, [load])
  const add = (e) => { e.preventDefault(); run(async () => { await post(`/shops/${id}/seats`, { name }); setName(''); await load() }) }
  const remove = (s) => run(async () => { await del(`/shops/${id}/seats/${s}`); await load() })
  return (
    <Section title="Seats">
      {list?.map((s) => <div key={s.id} className="row between"><span>{s.name}</span><button className="small danger" onClick={() => remove(s.id)}>Remove</button></div>)}
      <form onSubmit={add} className="row"><input required placeholder="Chair 1" value={name} onChange={(e) => setName(e.target.value)} /><button>Add seat</button></form>
      <Alert error={error} />
    </Section>
  )
}

function Team({ id, role }) {
  const [list, setList] = useState(null)
  const [f, setF] = useState({ email: '', role: 'STAFF' })
  const { error, run } = useAction()
  const load = useCallback(async () => setList(await get(`/shops/${id}/memberships`)), [id])
  useEffect(() => { run(load) }, [load])
  const add = (e) => { e.preventDefault(); run(async () => { await post(`/shops/${id}/memberships`, f); setF({ ...f, email: '' }); await load() }) }
  const remove = (u) => run(async () => { await del(`/shops/${id}/memberships/${u}`); await load() })
  const canManage = role === 'OWNER' || role === 'MANAGER'
  return (
    <Section title="Team">
      {list?.map((m) => <div key={m.userId} className="row between"><span>{m.name} <span className="muted">{m.email}</span> <span className="badge">{m.role}</span></span>{canManage && m.role !== 'OWNER' && <button className="small danger" onClick={() => remove(m.userId)}>Remove</button>}</div>)}
      {canManage && (
        <form onSubmit={add} className="row">
          <input required type="email" placeholder="Email of a signed-up user" value={f.email} onChange={(e) => setF({ ...f, email: e.target.value })} />
          <select value={f.role} onChange={(e) => setF({ ...f, role: e.target.value })}><option value="STAFF">Staff</option>{role === 'OWNER' && <option value="MANAGER">Manager</option>}</select>
          <button>Add</button>
        </form>
      )}
      <Alert error={error} />
    </Section>
  )
}

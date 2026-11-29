import { useEffect, useState, useCallback } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { get, post, patch, del, fmtDateTime, money } from '../api'
import { useAuth } from '../auth.jsx'
import { Alert, Section, useAction } from '../ui.jsx'

export default function Dashboard() {
  const [tab, setTab] = useState('appointments')
  const tabs = [['appointments', 'My bookings'], ['barber', 'Barber'], ['shops', 'My shops'], ['profile', 'Profile']]
  return (
    <>
      <h1>Dashboard</h1>
      <div className="tabs">
        {tabs.map(([k, l]) => <button key={k} className={tab === k ? 'tab active' : 'tab'} onClick={() => setTab(k)}>{l}</button>)}
      </div>
      {tab === 'appointments' && <Appointments />}
      {tab === 'barber' && <BarberTab />}
      {tab === 'shops' && <ShopsTab />}
      {tab === 'profile' && <ProfileTab />}
    </>
  )
}

export function ApptList({ items, onCancel, showCustomer }) {
  if (!items) return <p className="muted">Loading…</p>
  if (items.length === 0) return <p className="muted">Nothing here yet.</p>
  return (
    <table>
      <thead><tr><th>When</th><th>{showCustomer ? 'Customer' : 'Shop'}</th><th>Barber</th><th>Service</th><th>Status</th><th /></tr></thead>
      <tbody>
        {items.map((a) => (
          <tr key={a.id} className={a.status !== 'BOOKED' ? 'dim' : ''}>
            <td>{fmtDateTime(a.startsAt)}</td>
            <td>{showCustomer ? a.customerName : a.shopName}</td>
            <td>{a.barberName}</td>
            <td>{a.serviceName} <span className="muted">{money(a.priceCents)}</span></td>
            <td><span className={`badge ${a.status.toLowerCase()}`}>{a.status}</span></td>
            <td>{a.status === 'BOOKED' && onCancel && <button className="small danger" onClick={() => onCancel(a.id)}>Cancel</button>}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}

function Appointments() {
  const [items, setItems] = useState(null)
  const { error, run } = useAction()
  const load = useCallback(() => get('/appointments/me').then(setItems), [])
  useEffect(() => { run(load) }, [])
  const cancel = (id) => run(async () => { await post(`/appointments/${id}/cancel`); await load() })
  return (
    <Section title="My bookings" actions={<Link to="/">Book another</Link>}>
      <Alert error={error} />
      <ApptList items={items} onCancel={cancel} />
    </Section>
  )
}

function BarberTab() {
  const [me, setMe] = useState(null)
  const [agenda, setAgenda] = useState(null)
  const [invites, setInvites] = useState([])
  const { error, run } = useAction()
  const [form, setForm] = useState({ specialties: '', experienceYears: '', licenseNumber: '' })

  const load = useCallback(async () => {
    const m = await get('/profiles/me')
    setMe(m)
    if (m.barber) {
      const [a, i] = await Promise.all([get('/appointments/barber/me'), get('/shops/invitations/me')])
      setAgenda(a); setInvites(i)
    }
  }, [])
  useEffect(() => { run(load) }, [])

  const enroll = (e) => {
    e.preventDefault()
    run(async () => {
      await post('/profiles/me/enroll-barber', {
        specialties: form.specialties.split(',').map((s) => s.trim()).filter(Boolean),
        experienceYears: form.experienceYears === '' ? null : Number(form.experienceYears),
        licenseNumber: form.licenseNumber || null,
      })
      await load()
    })
  }
  const settings = (b) => run(async () => { await patch('/profiles/me/barber', b); await load() })
  const respond = (id, verb) => run(async () => { await post(`/shops/invitations/${id}/${verb}`); await load() })
  const cancel = (id) => run(async () => { await post(`/appointments/${id}/cancel`); await load() })

  if (!me) return <Alert error={error} />
  if (!me.barber) {
    return (
      <Section title="Become a barber">
        <p className="muted">Enroll to get a public profile, join shops, and take bookings.</p>
        <form onSubmit={enroll} className="stack">
          <label>Specialties (comma separated)<input value={form.specialties} onChange={(e) => setForm({ ...form, specialties: e.target.value })} placeholder="fade, beard trim" /></label>
          <label>Years of experience<input type="number" min="0" max="100" value={form.experienceYears} onChange={(e) => setForm({ ...form, experienceYears: e.target.value })} /></label>
          <label>License number (optional)<input value={form.licenseNumber} onChange={(e) => setForm({ ...form, licenseNumber: e.target.value })} /></label>
          <button>Enroll as barber</button>
        </form>
        <Alert error={error} />
      </Section>
    )
  }
  const b = me.barber
  return (
    <>
      <Alert error={error} />
      <Section title="Barber profile" actions={b.visibility === 'LISTED' && <Link to={`/b/${me.profile.slug}`}>View public page</Link>}>
        <p>Specialties: {b.specialties.join(', ') || '—'} · Experience: {b.experienceYears ?? '—'} years</p>
        <div className="row">
          <label>Visibility
            <select value={b.visibility} onChange={(e) => settings({ visibility: e.target.value })}>
              <option value="DRAFT">Draft (hidden)</option>
              <option value="LISTED">Listed (public)</option>
              <option value="UNLISTED">Unlisted (link only)</option>
            </select>
          </label>
          <label className="check"><input type="checkbox" checked={b.acceptingNewClients} onChange={(e) => settings({ acceptingNewClients: e.target.checked })} /> Accepting new clients</label>
        </div>
        <p className="muted small">Your barber ID (shops use it to invite you): <code>{b.profileId}</code></p>
      </Section>
      {invites.length > 0 && (
        <Section title="Shop invitations">
          {invites.map((i) => (
            <div key={i.id} className="row between">
              <span>{i.shopName} invited you to join</span>
              <span><button className="small" onClick={() => respond(i.id, 'accept')}>Accept</button> <button className="small secondary" onClick={() => respond(i.id, 'decline')}>Decline</button></span>
            </div>
          ))}
        </Section>
      )}
      <Section title="My schedule"><ApptList items={agenda} onCancel={cancel} showCustomer /></Section>
    </>
  )
}

function ShopsTab() {
  const nav = useNavigate()
  const [shops, setShops] = useState(null)
  const [form, setForm] = useState({ name: '', timezone: Intl.DateTimeFormat().resolvedOptions().timeZone })
  const { error, run } = useAction()
  useEffect(() => { run(async () => setShops(await get('/shops/mine'))) }, [])
  const create = (e) => {
    e.preventDefault()
    run(async () => { const s = await post('/shops', form); nav(`/manage/${s.id}`) })
  }
  return (
    <>
      <Section title="My shops">
        {shops === null ? <p className="muted">Loading…</p> : shops.length === 0 ? <p className="muted">You are not part of any shop yet.</p> : (
          <ul className="plain">{shops.map((s) => (
            <li key={s.id}><Link to={`/manage/${s.id}`}>{s.name}</Link><span><span className="badge">{s.role}</span> <span className={`badge ${s.status.toLowerCase()}`}>{s.status}</span></span></li>
          ))}</ul>
        )}
      </Section>
      <Section title="Create a shop">
        <form onSubmit={create} className="stack">
          <label>Shop name<input required value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} /></label>
          <label>Timezone (IANA)<input required value={form.timezone} onChange={(e) => setForm({ ...form, timezone: e.target.value })} /></label>
          <button>Create shop</button>
        </form>
        <Alert error={error} />
      </Section>
    </>
  )
}

function ProfileTab() {
  const { user, refresh } = useAuth()
  const nav = useNavigate()
  const [p, setP] = useState(null)
  const [ok, setOk] = useState('')
  const { error, run } = useAction()
  useEffect(() => { run(async () => setP((await get('/profiles/me')).profile)) }, [])
  if (!p) return <Alert error={error} />
  const save = (e) => {
    e.preventDefault()
    run(async () => {
      const r = await patch('/profiles/me', { displayName: p.displayName, bio: p.bio || '', phoneNumber: p.phoneNumber || '', timezone: p.timezone || '' })
      setP(r.profile); setOk('Saved'); setTimeout(() => setOk(''), 2000)
    })
  }
  const remove = () => {
    if (!confirm('Delete your account? Your personal data is anonymized and upcoming bookings are canceled. This cannot be undone.')) return
    run(async () => { await del('/profiles/me'); await refresh(); nav('/') })
  }
  return (
    <Section title="Profile">
      <p className="muted">Signed in as {user.email}</p>
      <form onSubmit={save} className="stack">
        <label>Display name<input required value={p.displayName} onChange={(e) => setP({ ...p, displayName: e.target.value })} /></label>
        <label>Phone<input value={p.phoneNumber || ''} onChange={(e) => setP({ ...p, phoneNumber: e.target.value })} /></label>
        <label>Timezone<input value={p.timezone || ''} onChange={(e) => setP({ ...p, timezone: e.target.value })} /></label>
        <label>Bio<textarea rows="3" value={p.bio || ''} onChange={(e) => setP({ ...p, bio: e.target.value })} /></label>
        <button>Save</button>
      </form>
      <Alert error={error} ok={ok} />
      <hr />
      <button className="danger" onClick={remove}>Delete my account</button>
    </Section>
  )
}

import { useEffect, useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { get, post, money, fmtTime, DAYS } from '../api'
import { useAuth } from '../auth.jsx'
import { Alert, Section, useAction } from '../ui.jsx'

export default function ShopPage() {
  const { slug } = useParams()
  const [data, setData] = useState(null)
  const [error, setError] = useState(null)

  useEffect(() => {
    get(`/shops/slug/${slug}`)
      .then(async (shop) => {
        const [hours, services, barbers] = await Promise.all([
          get(`/shops/${shop.id}/hours`), get(`/shops/${shop.id}/services`), get(`/shops/${shop.id}/barbers`),
        ])
        setData({ shop, hours, services, barbers })
      })
      .catch(setError)
  }, [slug])

  if (error) return <Alert error={error} />
  if (!data) return <p className="muted">Loading…</p>
  const { shop, hours, services, barbers } = data

  return (
    <>
      <h1>{shop.name}</h1>
      <p className="muted">{shop.formattedAddress || [shop.addressLine1, shop.city, shop.countryCode].filter(Boolean).join(', ')}</p>
      {shop.status !== 'ACTIVE' && <div className="alert error">This shop is not accepting bookings right now ({shop.status.toLowerCase()}).</div>}
      {shop.description && <p>{shop.description}</p>}
      <div className="cols">
        <div>
          {shop.status === 'ACTIVE' && <BookingWidget shop={shop} services={services} barbers={barbers} />}
        </div>
        <div>
          <Section title="Services">
            {services.length === 0 ? <p className="muted">No services listed.</p> : (
              <ul className="plain">{services.map((s) => (
                <li key={s.id}><span>{s.name} <span className="muted">· {s.durationMinutes} min</span></span><strong>{money(s.priceCents)}</strong></li>
              ))}</ul>
            )}
          </Section>
          <Section title="Barbers">
            {barbers.length === 0 ? <p className="muted">No barbers yet.</p> : (
              <ul className="plain">{barbers.map((b) => (
                <li key={b.id}>{b.claimed ? <Link to={`/b/${b.slug}`}>{b.displayName}</Link> : b.displayName}<span className="muted">{b.specialties.join(', ')}</span></li>
              ))}</ul>
            )}
          </Section>
          <Section title="Opening hours">
            {hours.length === 0 ? <p className="muted">Not set.</p> : (
              <ul className="plain">{hours.map((h, i) => <li key={i}><span>{DAYS[h.dayOfWeek - 1]}</span><span>{h.opensAt}–{h.closesAt}</span></li>)}</ul>
            )}
            <p className="muted small">Times are in {shop.timezone}.</p>
          </Section>
        </div>
      </div>
    </>
  )
}

function BookingWidget({ shop, services, barbers, preselectBarber }) {
  const { user } = useAuth()
  const nav = useNavigate()
  const today = new Date().toISOString().slice(0, 10)
  const [serviceId, setServiceId] = useState('')
  const [barberId, setBarberId] = useState(preselectBarber || '')
  const [date, setDate] = useState(today)
  const [slots, setSlots] = useState(null)
  const [loadErr, setLoadErr] = useState(null)
  const { busy, error, run } = useAction()

  useEffect(() => {
    setSlots(null); setLoadErr(null)
    if (!serviceId || !barberId || !date) return
    get(`/shops/${shop.id}/availability?barberId=${barberId}&serviceId=${serviceId}&date=${date}`)
      .then((r) => setSlots(r.slots)).catch(setLoadErr)
  }, [serviceId, barberId, date, shop.id])

  const book = (startsAt) =>
    run(async () => {
      if (!user) return nav('/login', { state: { from: `/s/${shop.slug}` } })
      await post('/appointments', { shopId: shop.id, barberId, serviceId, startsAt })
      nav('/dashboard')
    })

  return (
    <Section title="Book an appointment">
      <div className="stack">
        <label>Service
          <select value={serviceId} onChange={(e) => setServiceId(e.target.value)}>
            <option value="">Choose…</option>
            {services.map((s) => <option key={s.id} value={s.id}>{s.name} — {money(s.priceCents)}</option>)}
          </select>
        </label>
        <label>Barber
          <select value={barberId} onChange={(e) => setBarberId(e.target.value)}>
            <option value="">Choose…</option>
            {barbers.map((b) => <option key={b.id} value={b.id}>{b.displayName}</option>)}
          </select>
        </label>
        <label>Date
          <input type="date" min={today} value={date} onChange={(e) => setDate(e.target.value)} />
        </label>
      </div>
      <Alert error={loadErr || error} />
      {slots && (slots.length === 0 ? <p className="muted">No free times on this day.</p> : (
        <>
          <p className="muted small">Times shown in {shop.timezone}. {user ? '' : 'You will be asked to sign in.'}</p>
          <div className="slots">
            {slots.map((s) => <button key={s} className="slot" disabled={busy} onClick={() => book(s)}>{fmtTime(s, shop.timezone)}</button>)}
          </div>
        </>
      ))}
    </Section>
  )
}

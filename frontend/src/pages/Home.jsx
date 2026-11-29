import { useEffect, useState } from 'react'
import { Link } from 'react-router-dom'
import { get } from '../api'
import { Alert } from '../ui.jsx'

export default function Home() {
  const [shops, setShops] = useState(null)
  const [barbers, setBarbers] = useState(null)
  const [error, setError] = useState(null)

  useEffect(() => {
    Promise.all([get('/shops'), get('/profiles/barbers')])
      .then(([s, b]) => { setShops(s); setBarbers(b) })
      .catch(setError)
  }, [])

  return (
    <>
      <h1>Find your barber</h1>
      <p className="muted">Browse shops and independent barbers, then book a time that works.</p>
      <Alert error={error} />
      <h2>Shops</h2>
      {shops === null ? <p className="muted">Loading…</p> : shops.length === 0 ? (
        <p className="muted">No shops are open yet. Sign in and create the first one from your dashboard.</p>
      ) : (
        <div className="grid">
          {shops.map((s) => (
            <Link key={s.id} to={`/s/${s.slug}`} className="card link-card">
              <h3>{s.name}</h3>
              <p className="muted">{[s.city, s.countryCode].filter(Boolean).join(', ') || s.timezone}</p>
              {s.description && <p>{s.description.slice(0, 120)}</p>}
            </Link>
          ))}
        </div>
      )}
      <h2>Barbers</h2>
      {barbers === null ? null : barbers.length === 0 ? (
        <p className="muted">No listed barbers yet.</p>
      ) : (
        <div className="grid">
          {barbers.map((b) => (
            <Link key={b.id} to={`/b/${b.slug}`} className="card link-card">
              <h3>{b.displayName}</h3>
              <p className="muted">{b.specialties.join(' · ') || 'Barber'}</p>
              {b.experienceYears != null && <p>{b.experienceYears} years experience</p>}
            </Link>
          ))}
        </div>
      )}
    </>
  )
}

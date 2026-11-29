import { useEffect, useState } from 'react'
import { Link, useParams } from 'react-router-dom'
import { get } from '../api'
import { Alert, Section } from '../ui.jsx'

export default function BarberPage() {
  const { slug } = useParams()
  const [data, setData] = useState(null)
  const [error, setError] = useState(null)
  useEffect(() => { get(`/profiles/barbers/${slug}`).then(setData).catch(setError) }, [slug])
  if (error) return <Alert error={error} />
  if (!data) return <p className="muted">Loading…</p>
  const { barber: b, shops } = data
  return (
    <>
      <h1>{b.displayName}</h1>
      <p className="muted">{b.specialties.join(' · ')}</p>
      {b.experienceYears != null && <p>{b.experienceYears} years of experience</p>}
      {b.bio && <p>{b.bio}</p>}
      {!b.acceptingNewClients && <div className="alert error">Not accepting new clients right now.</div>}
      <Section title="Book at">
        {shops.length === 0 ? <p className="muted">Not part of an open shop yet.</p> : (
          <ul className="plain">{shops.map((s) => <li key={s.id}><Link to={`/s/${s.slug}`}>{s.name}</Link></li>)}</ul>
        )}
      </Section>
    </>
  )
}

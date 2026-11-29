import { useEffect, useRef, useState } from 'react'
import { useNavigate, useSearchParams } from 'react-router-dom'
import { post } from '../api'
import { useAuth } from '../auth.jsx'
import { Alert } from '../ui.jsx'

export default function Verify() {
  const [params] = useSearchParams()
  const nav = useNavigate()
  const { refresh } = useAuth()
  const [error, setError] = useState(null)
  const started = useRef(false)

  useEffect(() => {
    if (started.current) return // links are single-use: never verify twice (StrictMode)
    started.current = true
    const token = params.get('token')
    if (!token) return setError(new Error('Missing token'))
    post('/auth/magic-link/verify', { token })
      .then(async (r) => { await refresh(); nav(r.redirectUrl || '/dashboard', { replace: true }) })
      .catch(setError)
  }, [])

  return error ? <Alert error={error} /> : <p className="muted">Signing you in…</p>
}

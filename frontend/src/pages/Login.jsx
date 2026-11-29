import { useState } from 'react'
import { Link } from 'react-router-dom'
import { post } from '../api'
import { Alert, useAction } from '../ui.jsx'

export default function Login() {
  const [email, setEmail] = useState('')
  const [sent, setSent] = useState(null)
  const { busy, error, run } = useAction()

  const submit = (e) => {
    e.preventDefault()
    run(async () => setSent(await post('/auth/magic-link/request', { email })))
  }

  return (
    <div className="narrow">
      <h1>Sign in</h1>
      <p className="muted">No password needed. We send you a one-time link.</p>
      <form onSubmit={submit} className="stack">
        <label>Email
          <input type="email" required value={email} onChange={(e) => setEmail(e.target.value)} placeholder="you@example.com" />
        </label>
        <button disabled={busy}>{busy ? 'Sending…' : 'Email me a link'}</button>
      </form>
      <Alert error={error} />
      {sent && (
        <div className="alert ok">
          <p>{sent.message}</p>
          {sent.devLink && (
            <p>
              <strong>Development mode:</strong> email is not configured, so use this link directly:{' '}
              <Link to={sent.devLink.replace(/^https?:\/\/[^/]+/, '')}>Sign in now</Link>
            </p>
          )}
        </div>
      )}
    </div>
  )
}

import { useState } from 'react'

export function Alert({ error, ok }) {
  if (!error && !ok) return null
  return <div className={error ? 'alert error' : 'alert ok'}>{error?.message || error || ok}</div>
}

export function Section({ title, children, actions }) {
  return (
    <section className="card">
      <div className="card-head">
        <h3>{title}</h3>
        <div>{actions}</div>
      </div>
      {children}
    </section>
  )
}

// Runs an async action, tracking busy + error state.
export function useAction() {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState(null)
  const run = async (fn) => {
    setBusy(true)
    setError(null)
    try {
      return await fn()
    } catch (e) {
      setError(e)
    } finally {
      setBusy(false)
    }
  }
  return { busy, error, run, setError }
}

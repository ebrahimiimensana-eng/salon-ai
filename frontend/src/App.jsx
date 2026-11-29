import { Link, NavLink, Route, Routes, Navigate, useLocation } from 'react-router-dom'
import { useAuth } from './auth.jsx'
import Home from './pages/Home.jsx'
import Login from './pages/Login.jsx'
import Verify from './pages/Verify.jsx'
import ShopPage from './pages/ShopPage.jsx'
import BarberPage from './pages/BarberPage.jsx'
import Dashboard from './pages/Dashboard.jsx'
import ManageShop from './pages/ManageShop.jsx'

function Protected({ children }) {
  const { user } = useAuth()
  const loc = useLocation()
  if (user === undefined) return <p className="muted">Loading…</p>
  if (user === null) return <Navigate to="/login" state={{ from: loc.pathname }} replace />
  return children
}

export default function App() {
  const { user, logout } = useAuth()
  return (
    <>
      <header className="nav">
        <Link to="/" className="brand">✂ Barbershop</Link>
        <nav>
          <NavLink to="/">Discover</NavLink>
          {user && <NavLink to="/dashboard">Dashboard</NavLink>}
          {user ? (
            <button className="link" onClick={logout}>Sign out ({user.email})</button>
          ) : (
            <NavLink to="/login">Sign in</NavLink>
          )}
        </nav>
      </header>
      <main className="container">
        <Routes>
          <Route path="/" element={<Home />} />
          <Route path="/login" element={<Login />} />
          <Route path="/auth/verify" element={<Verify />} />
          <Route path="/s/:slug" element={<ShopPage />} />
          <Route path="/b/:slug" element={<BarberPage />} />
          <Route path="/dashboard" element={<Protected><Dashboard /></Protected>} />
          <Route path="/manage/:id" element={<Protected><ManageShop /></Protected>} />
          <Route path="*" element={<p>Page not found.</p>} />
        </Routes>
      </main>
    </>
  )
}

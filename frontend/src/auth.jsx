import { createContext, useContext, useEffect, useState, useCallback } from 'react'
import { get, post } from './api'

const Ctx = createContext(null)
export const useAuth = () => useContext(Ctx)

export function AuthProvider({ children }) {
  const [user, setUser] = useState(undefined) // undefined = loading, null = signed out

  const refresh = useCallback(async () => {
    try {
      setUser(await get('/auth/me'))
    } catch {
      setUser(null)
    }
  }, [])

  useEffect(() => { refresh() }, [refresh])

  const logout = async () => {
    await post('/auth/logout')
    setUser(null)
  }

  return <Ctx.Provider value={{ user, refresh, logout }}>{children}</Ctx.Provider>
}

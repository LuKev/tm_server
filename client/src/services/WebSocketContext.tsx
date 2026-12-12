import React, { createContext, useContext, useEffect, useState, useCallback, useRef } from 'react'
import { useGameStore } from '../stores/gameStore'
import type { GameState } from '../types/game.types'

interface WebSocketMessage {
  type: string
  payload?: unknown
}

type ActionListener = (message: WebSocketMessage) => void

interface WebSocketContextType {
  onActionResult: (listener: ActionListener) => () => void
  isConnected: boolean
  connectionGeneration: number
  sendMessage: (message: unknown) => void
  lastMessage: unknown
  connectionStatus: 'connecting' | 'connected' | 'disconnected' | 'error'
}

const WebSocketContext = createContext<WebSocketContextType | null>(null)

// eslint-disable-next-line react-refresh/only-export-components
export const useWebSocket = (): WebSocketContextType => {
  const context = useContext(WebSocketContext)
  if (!context) {
    throw new Error('useWebSocket must be used within a WebSocketProvider')
  }
  return context
}

interface WebSocketProviderProps {
  children: React.ReactNode
}

type TestWebSocketWindow = Window & {
  __TM_TEST_IS_CONNECTED__?: () => boolean
  __TM_TEST_SEND_MESSAGE__?: (message: unknown) => void
  __TM_TEST_CLOSE_WEBSOCKET__?: () => void
}

const websocketURL = (location: Location, configuredAPIURL?: string): string => {
  const configured = configuredAPIURL?.trim()
  const baseURL = configured === '' ? location.origin : configured ?? location.origin
  const url = new URL('/api/ws', baseURL)
  url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:'
  return url.toString()
}

export const WebSocketProvider: React.FC<WebSocketProviderProps> = ({ children }) => {
  // Receipts are events. Two consecutive frames can share one React render.
  const listeners = useRef(new Set<ActionListener>())
  const onActionResult = useCallback((listener: ActionListener) => {
    listeners.current.add(listener)
    return () => { listeners.current.delete(listener) }
  }, [])
  const [connectionGeneration, setConnectionGeneration] = useState(0)
  const [lastMessage, setLastMessage] = useState<unknown>(null)
  const [connectionStatus, setConnectionStatus] = useState<'connecting' | 'connected' | 'disconnected' | 'error'>('disconnected')
  const wsRef = useRef<WebSocket | null>(null)
  const reconnectTimeoutRef = useRef<NodeJS.Timeout | undefined>(undefined)

  const installTestHooks = useCallback((ws: WebSocket | null) => {
    if (!import.meta.env.DEV || typeof window === 'undefined') return
    const testWindow = window as TestWebSocketWindow
    if (!ws) {
      testWindow.__TM_TEST_IS_CONNECTED__ = () => false
      testWindow.__TM_TEST_SEND_MESSAGE__ = undefined
      testWindow.__TM_TEST_CLOSE_WEBSOCKET__ = undefined
      return
    }
    testWindow.__TM_TEST_IS_CONNECTED__ = () => ws.readyState === WebSocket.OPEN
    testWindow.__TM_TEST_SEND_MESSAGE__ = (message: unknown) => {
      if (ws.readyState !== WebSocket.OPEN) {
        throw new Error('WebSocket is not connected')
      }
      const payload = typeof message === 'string' ? message : JSON.stringify(message)
      ws.send(payload)
    }
    testWindow.__TM_TEST_CLOSE_WEBSOCKET__ = import.meta.env.VITE_ENABLE_TEST_HOOKS === '1' ? () => { ws.close(); } : undefined
  }, [])

  const connect = useCallback(() => {
    if (wsRef.current?.readyState === WebSocket.OPEN || wsRef.current?.readyState === WebSocket.CONNECTING) {
      return
    }

    setConnectionStatus('connecting')
    const configuredAPIURL = (import.meta.env as Record<string, unknown>).VITE_API_URL
    const wsUrl = websocketURL(
      window.location,
      typeof configuredAPIURL === 'string' ? configuredAPIURL : undefined,
    )

    const ws = new WebSocket(wsUrl);
    wsRef.current = ws
    installTestHooks(ws)

    ws.onopen = () => {
      if (wsRef.current !== ws) return
      setConnectionGeneration((generation) => generation + 1)
      setConnectionStatus('connected')
    }

    ws.onmessage = (event) => {
      if (wsRef.current !== ws) return
      try {
        const payload = typeof event.data === 'string' ? event.data : ''
        const data = JSON.parse(payload) as WebSocketMessage

        // Handle game_state_update messages
        if (data.type === 'game_state_update' && data.payload) {
          useGameStore.getState().setGameState(data.payload as GameState)
        }

        if (data.type === 'action_accepted' || data.type === 'action_rejected') {
          listeners.current.forEach(listener => { listener(data) })
        }
        setLastMessage(data)
      } catch {
        // If not JSON, treat as plain text
        setLastMessage(event.data)
      }
    }

    ws.onerror = (_error) => {
      if (wsRef.current !== ws) return
      setConnectionStatus('error')
    }

    ws.onclose = () => {
      if (wsRef.current !== ws) return
      wsRef.current = null
      setConnectionStatus('disconnected')
      installTestHooks(null)

      // Attempt to reconnect after 3 seconds
      reconnectTimeoutRef.current = setTimeout(() => {
        connect()
      }, 3000)
    }

  }, [installTestHooks])

  const sendMessage = useCallback((message: unknown) => {
    if (wsRef.current?.readyState === WebSocket.OPEN) {
      const payload = typeof message === 'string' ? message : JSON.stringify(message)
      wsRef.current.send(payload)
    } else {
      console.warn('WebSocket is not connected')
    }
  }, [])

  useEffect(() => {
    connect()

    return () => {
      if (reconnectTimeoutRef.current) {
        clearTimeout(reconnectTimeoutRef.current)
      }
      const ws = wsRef.current
      wsRef.current = null
      installTestHooks(null)
      if (ws) {
        ws.close()
      }
    }
  }, [connect, installTestHooks])

  return (
    <WebSocketContext.Provider value={{ onActionResult, isConnected: connectionStatus === 'connected', connectionGeneration, sendMessage, lastMessage, connectionStatus }}>
      {children}
    </WebSocketContext.Provider>
  )
}

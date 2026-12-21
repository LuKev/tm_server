import { FactionType, type PlayerState } from '../types/game.types'
import { Modal } from './shared/Modal'
import { useState } from 'react'

type Exchange = { id: string; pay: string; get: string; limit: number }

export function exchanges(player: PlayerState, faction: FactionType): Exchange[] {
  const { workers, priests, coins, power } = player.resources
  const doubled = faction === FactionType.TheEnlightened && player.hasStrongholdAbility
  const wyrm = faction === FactionType.ChildrenOfTheWyrm
  const rows = [
    { id: 'power_to_coin', pay: '1 power', get: doubled ? '2 coins' : '1 coin', limit: power.powerIII },
    { id: 'power_to_worker', pay: '3 power', get: doubled ? '2 workers' : '1 worker', limit: Math.floor(power.powerIII / 3) },
    { id: 'power_to_priest', pay: '5 power', get: doubled ? 'Up to 2 priests' : '1 priest', limit: Math.min(Math.floor(power.powerIII / 5), player.priestCapacity ?? 7) },
    { id: 'priest_to_worker', pay: '1 priest', get: faction === FactionType.DynionGeifr ? '2 workers + 2 coins' : '1 worker', limit: priests },
    { id: 'worker_to_coin', pay: '1 worker', get: '1 coin', limit: workers },
    { id: 'burn', pay: wyrm ? 'Burn 3 in II' : 'Burn 2 in II', get: wyrm ? '2 in III' : '1 in III', limit: Math.floor(power.powerII / (wyrm ? 3 : 2)) },
  ]
  if (faction === FactionType.TheEnlightened) rows.push({ id: 'coin_to_power', pay: '1 coin', get: '1 power token', limit: coins })
  if (faction === FactionType.Alchemists) rows.push(
    { id: 'alchemists_vp_to_coin', pay: '1 VP', get: '1 coin', limit: player.victoryPoints ?? 0 },
    { id: 'alchemists_coin_to_vp', pay: '2 coins', get: '1 VP', limit: Math.floor(coins / 2) },
  )
  return rows
}

export function ConversionMenu({ player, faction, enabled, onClose, convert, error, undoTurn }: {
  player: PlayerState
  faction: FactionType
  enabled: boolean
  onClose: () => void
  convert: (id: string, amount: number) => void
  error: string | null
  undoTurn?: () => void
}): React.ReactElement {
  const [amount, setAmount] = useState(1)
  const { workers, priests, coins, power } = player.resources
  const rows = exchanges(player, faction)
  return <Modal isOpen onClose={onClose} title="Conversions" testId="conversion-menu"
    footer={<>
      {undoTurn && <button type="button" className="game-action-button" onClick={undoTurn}>Undo turn</button>}
      <button type="button" className="game-action-button" onClick={onClose}>Done</button>
    </>}>
    <div className="exchange-wallet" aria-live="polite">
      <span>{coins} {coins === 1 ? 'coin' : 'coins'}</span>
      <span>{workers} {workers === 1 ? 'worker' : 'workers'}</span>
      <span>{priests} {priests === 1 ? 'priest' : 'priests'}</span>
      {faction === FactionType.Alchemists && <span>{player.victoryPoints ?? 0} VP</span>}
      <span>Power {power.powerI} / {power.powerII} / {power.powerIII}</span>
    </div>
    <div className="exchange-amount">
      <strong>Quantity</strong>
      <button aria-label="Decrease quantity" disabled={amount <= 1} onClick={() => { setAmount(amount - 1) }}>−</button>
      <output>{amount}</output>
      <button aria-label="Increase quantity" disabled={!enabled || !rows.some(r => r.limit > amount)} onClick={() => { setAmount(amount + 1) }}>+</button>
    </div>
    {!enabled && <p>Available before or after your main action.</p>}
    {error && <p role="alert">{error}</p>}
    <div className="exchange-list">
      {rows.map(row => <button type="button" key={row.id} disabled={!enabled || row.limit < amount}
        data-testid={`exchange-${row.id}`}
        onClick={() => { convert(row.id, amount); setAmount(1) }}>
        <span>{row.pay}</span><span>→</span><strong>{row.get}</strong><span>×{amount}</span>
      </button>)}
    </div>
    <small>Tap to exchange immediately. Burning permanently removes a token per exchange.</small>
  </Modal>
}

import { TerrainType } from '../types/game.types'
import { TERRAIN_COLORS } from '../utils/colors'

export function cultCost(from: TerrainType | undefined, to: TerrainType, home: TerrainType, giants: boolean): number {
  if (from === undefined || from >= TerrainType.River || from === home) return Infinity
  if (giants) return to === home ? 2 : Infinity
  if (to === TerrainType.Ice) return 1
  const delta = (to - from + 7) % 7
  if (delta === 1 || delta === 6) return 1
  if ((delta === 2 && (from + 1) % 7 !== home) || (delta === 5 && (from + 6) % 7 !== home)) return 2
  return Infinity
}

export function TerrainWheel({ choices, selected, onChange, disabled, testId = 'hex-action-target-terrain' }: {
  choices: { id: TerrainType; name: string }[]
  selected: TerrainType
  onChange: (value: TerrainType) => void
  disabled?: (value: TerrainType) => boolean
  testId?: string
}): React.ReactElement {
  return <div className="terrain-wheel" role="group" aria-label="Target terrain" data-testid={testId}>
    {choices.map(({ id, name }, i) => {
      const angle = 2 * Math.PI * i / choices.length
      const active = id === selected
      return <button key={id} type="button" title={name} aria-label={name}
        aria-pressed={active} disabled={disabled?.(id)}
        data-testid={`${testId}-${String(id)}`}
        style={{
          left: `${50 + 37 * Math.sin(angle)}%`,
          top: `${50 - 37 * Math.cos(angle)}%`,
          backgroundColor: TERRAIN_COLORS[id],
          color: id === TerrainType.Swamp ? 'white' : '#16232d',
        }}
        onClick={() => { onChange(id) }}>{active ? '✓' : ''}</button>
    })}
    <span>{TerrainType[selected]}</span>
  </div>
}

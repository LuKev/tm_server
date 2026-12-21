import React from 'react';
import { BonusCardType, FactionType, GamePhase, type GameState, type IncomePreview, type PlayerState } from '../../types/game.types';
import { FACTIONS } from '../../data/factions';
import { FACTION_COLORS } from '../../utils/colors';
import { CoinIcon, WorkerIcon, PriestIcon, PowerCircleIcon } from '../shared/Icons';
import { ResourceAmount } from '../shared/GamePrimitives';
import { ShippingDiggingDisplay } from '../shared/ShippingDiggingDisplay';

const resolveFactionType = (player: PlayerState): FactionType | null => {
  const raw: unknown = (player as unknown as { faction?: unknown; Faction?: unknown }).faction
    ?? (player as unknown as { Faction?: unknown }).Faction;

  if (raw === undefined || raw === null) return null;

  if (typeof raw === 'number') return raw as FactionType;

  if (typeof raw === 'string') {
    const found = FACTIONS.find(f => f.type === raw || f.name === raw);
    return found ? found.id : null;
  }

  if (typeof raw === 'object') {
    if ('Type' in raw) return (raw as { Type: number }).Type as FactionType;
    if ('type' in raw) return (raw as { type: number }).type as FactionType;
  }

  return null;
};

const resources = [['coins', 'C'], ['workers', 'W'], ['priests', 'P'], ['power', 'PW']] as const;

function NextIncome({ income }: { income: IncomePreview }) {
  const { cult, powerTokens = 0 } = income;
  const cultAmounts = cult && resources
    .filter(([key]) => cult[key] > 0)
    .map(([key, unit]) => `+${String(cult[key])}${unit}`)
    .join(' ');
  return (
    <div className="summary-income">
      <strong>Next Income</strong>
      {resources.map(([key, unit]) => <span key={key}>+{income[key]}{unit}</span>)}
      {cultAmounts && <span>(incl. {cultAmounts} from cults)</span>}
      {income.spades > 0 && <span>+{income.spades} cult spade{income.spades === 1 ? '' : 's'}</span>}
      {powerTokens > 0 && <span>+{powerTokens} cult power token{powerTokens === 1 ? '' : 's'}</span>}
    </div>
  );
}

export const PlayerSummaryBar: React.FC<{ gameState: GameState; localPlayerId?: string | null; showIncomePreview?: boolean }> = ({
  gameState,
  localPlayerId,
  showIncomePreview = false,
}) => {
  if (!gameState.players) return null;

  const playerIds =
    gameState.turnOrder && gameState.turnOrder.length > 0
      ? gameState.turnOrder
      : Object.keys(gameState.players).sort();

  const currentPlayerId = gameState.phase === GamePhase.End ? undefined : gameState.turnOrder?.[gameState.currentTurn];
  const playerCount = playerIds.length;
  const incomePending = (gameState.round?.round ?? 0) < 6
    || Object.values(gameState.pendingCultRewardSpades ?? {}).some(count => count > 0);

  // Height is controlled by the surrounding grid item (we render full height).
  return (
    <div
      data-testid="player-summary-bar"
      style={{
        display: 'grid',
        gap: '0.5rem',
        gridTemplateColumns: `repeat(${String(Math.max(1, playerCount))}, minmax(0, 1fr))`,
        // Single-row grid: force the row to fill the available height so cards can stretch vertically.
        gridTemplateRows: '1fr',
        alignItems: 'stretch',
        width: '100%',
        height: '100%',
      }}
    >
      {playerIds.map((pid, idx) => {
        const player = gameState.players[pid];
        if (!player) return null;

        const turnOrderIndex = gameState.turnOrder ? gameState.turnOrder.indexOf(pid) : -1;
        const turnOrderNumber = turnOrderIndex !== -1 ? turnOrderIndex + 1 : idx + 1;

        const factionType = resolveFactionType(player) ?? FactionType.Unknown;
        const factionName = FACTIONS.find(f => f.id === factionType)?.name;
        const factionColor = FACTION_COLORS[factionType] ?? '#9ca3af';
        const isCurrent = pid === currentPlayerId;
        const isLocal = !!localPlayerId && pid === localPlayerId;

        const heldBonusCards = [
          ...(gameState.bonusCards?.playerCards?.[pid] !== undefined ? [gameState.bonusCards.playerCards[pid]] : []),
          ...((gameState.bonusCards?.playerExtraCards?.[pid] ?? []) as BonusCardType[]),
        ];
        const hasTempShippingBonus = heldBonusCards.includes(BonusCardType.Shipping);
        const shippingLevel = (player as unknown as { shipping?: number }).shipping ?? 0;
        const diggingLevel = (player as unknown as { digging?: number }).digging ?? 0;
        const vp = player.victoryPoints ?? player.VictoryPoints ?? 0;
        const firewalkersMarkerVp = factionType === FactionType.Firewalkers ? player.firewalkersBlockerVp : undefined;
        const incomePreview = gameState.nextRoundIncome?.[pid] ?? null

        return (
          <div
            key={pid}
            className="player-summary-card"
            data-current={isCurrent}
            data-local={isLocal}
          >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '0.35rem', fontSize: '0.8rem', lineHeight: 1 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem', minWidth: 0 }}>
                <div
                  style={{
                    width: '0.5rem',
                    height: '0.5rem',
                    borderRadius: '9999px',
                    border: '1px solid #d1d5db',
                    backgroundColor: factionColor,
                    flexShrink: 0,
                  }}
                  title={FactionType[factionType]}
                />
                <div style={{ display: 'flex', alignItems: 'center', gap: '0.25rem', color: 'var(--game-text)', fontWeight: 600, minWidth: 0 }}>
                  <span style={{ flexShrink: 0 }}>#{turnOrderNumber}</span>
                  <span className="summary-identity" title={player.name}>
                    <strong>{factionName}</strong>
                    <span>{player.name}</span>
                  </span>
                  <span style={{ color: '#9ca3af' }}>|</span>
                  <span style={{ fontWeight: 700, flexShrink: 0, whiteSpace: 'nowrap' }}>{vp} VP</span>
                  {firewalkersMarkerVp !== undefined && (
                    <span
                      title="Firewalkers VP marker"
                      style={{
                        border: '1px solid #fdba74',
                        borderRadius: '9999px',
                        color: '#9a3412',
                        backgroundColor: '#fff7ed',
                        fontSize: '0.7rem',
                        fontWeight: 700,
                        lineHeight: 1,
                        padding: '0.12rem 0.35rem',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      Marker {firewalkersMarkerVp}
                    </span>
                  )}
                </div>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem', flexShrink: 0 }}>
                {isLocal && (
                  <div style={{ fontSize: '0.7rem', fontWeight: 700, color: '#1d4ed8', lineHeight: 1 }}>
                    YOU
                  </div>
                )}
                {isCurrent && (
                  <div style={{ fontSize: '0.75rem', fontWeight: 700, color: '#1f2937', lineHeight: 1 }}>
                    TURN
                  </div>
                )}
              </div>
            </div>

            <div className="player-summary-resources">
              <ResourceAmount label="Coins" value={player.resources.coins} icon={<CoinIcon style={{ width: '1.15em', height: '1.15em' }} />} />
              <ResourceAmount label="Workers" value={player.resources.workers} icon={<WorkerIcon style={{ width: '1.15em', height: '1.15em' }} />} />
              <ResourceAmount label="Priests" value={player.resources.priests} icon={<PriestIcon style={{ width: '1.15em', height: '1.15em' }} />} />
              <ResourceAmount label="Power bowls I / II / III" value={`${String(player.resources.power.powerI)}/${String(player.resources.power.powerII)}/${String(player.resources.power.powerIII)}`} icon={<PowerCircleIcon style={{ width: '1.05em', height: '1.05em' }} />} />
              <div style={{ marginLeft: 'auto', display: 'flex', alignItems: 'center', flexShrink: 0 }}>
                <ShippingDiggingDisplay
                  factionType={factionType}
                  shipping={shippingLevel}
                  diggingLevel={diggingLevel}
                  hasTempShippingBonus={hasTempShippingBonus}
                  compact={true}
                />
              </div>
            </div>

            {showIncomePreview && incomePending && incomePreview && (
              <NextIncome income={incomePreview} />
            )}
          </div>
        );
      })}
    </div>
  );
};

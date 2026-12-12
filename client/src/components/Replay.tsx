import { GamePanel } from './shared/GamePrimitives'
import { useParams } from 'react-router-dom'
import { useMemo, useEffect, useState, useCallback, useRef } from 'react'
import { GameBoard } from './GameBoard/GameBoard'
import { ScoringTiles } from './GameBoard/ScoringTiles'
import { TownTiles } from './GameBoard/TownTiles'
import { FavorTiles } from './GameBoard/FavorTiles'
import { PassingTiles } from './GameBoard/PassingTiles'
import { PlayerBoards } from './GameBoard/PlayerBoards'
import { PlayerSummaryBar } from './GameBoard/PlayerSummaryBar'
import { CultTracks } from './CultTracks/CultTracks'
import { useGameStore } from '../stores/gameStore'
import { CultType, GamePhase, type GameState } from '../types/game.types'
import { getCultPositions } from '../utils/gameUtils'
import { Responsive, WidthProvider } from 'react-grid-layout'
import 'react-grid-layout/css/styles.css'
import 'react-resizable/css/styles.css'
import './Game.css'
import { ReplayControls } from './ReplayControls'
import { ReplayLog, type LogLocation } from './ReplayLog'
import { MissingInfoModal, type MissingInfo } from './MissingInfoModal'
import { EndGameScoring } from './EndGameScoring'
import { BONUS_CARD_MAPPING } from '../data/constants'
import { useGameLayout } from '../hooks/useGameLayout'

const ResponsiveGridLayout = WidthProvider(Responsive)

export const Replay = (): React.ReactElement => {
    const { gameId } = useParams()
    const [owner] = useState(() => Symbol(gameId))
    const setGameState = useCallback((snapshot: GameState) => {
        useGameStore.getState().setGameState(snapshot, owner)
    }, [owner])
    useEffect(() => useGameStore.getState().enterReplay(owner), [owner])
    const gameState = useGameStore((state) => state.gameState)

    // Replay specific state
    const [currentIndex, setCurrentIndex] = useState(0)
    const [totalActions, setTotalActions] = useState(0)
    const [logStrings, setLogStrings] = useState<string[]>([])
    const [logLocations, setLogLocations] = useState<LogLocation[]>([])
    const [isAutoPlaying, setIsAutoPlaying] = useState(false)
    const [autoPlaySpeed] = useState(200) // ms
    const [missingInfo, setMissingInfo] = useState<MissingInfo | null>(null)
    // Server commands mutate a shared cursor. Acquire synchronously, even before React re-renders.
    const inFlight = useRef(false)
    const [busy, setBusy] = useState(false)
    const run = useCallback(async (command: () => Promise<void>) => {
        if (inFlight.current || useGameStore.getState().replayOwner !== owner) return
        inFlight.current = true
        setBusy(true)
        try {
            await command()
        } finally {
            inFlight.current = false
            setBusy(false)
        }
    }, [owner])
    const [players, setPlayers] = useState<string[]>([])


    const availableBonusCardIds = useMemo(() => {
        if (!gameState?.bonusCards) return [];
        // Extract available and taken cards
        const available = Object.keys(gameState.bonusCards.available).map(Number);
        const taken = [
            ...Object.values(gameState.bonusCards.playerCards).map(Number),
            ...Object.values(gameState.bonusCards.playerExtraCards ?? {}).flatMap((cards) => cards.map(Number)),
        ];
        // Combine and deduplicate
        const allIds = Array.from(new Set([...available, ...taken]));

        // Sort by ID (which corresponds to the original BON number order 0-9)
        allIds.sort((a, b) => a - b);

        // Map to strings
        return allIds.map(id => BONUS_CARD_MAPPING[id]).filter(s => s);
    }, [gameState]);

    const numCards = (gameState?.bonusCards && availableBonusCardIds.length > 0) ? availableBonusCardIds.length : 9

    const availableTownTiles = useMemo(() => {
        if (!gameState?.townTiles?.available) return [];
        const tiles: number[] = [];
        Object.entries(gameState.townTiles.available).forEach(([id, count]) => {
            for (let i = 0; i < count; i++) {
                tiles.push(Number(id));
            }
        });
        return tiles.sort((a, b) => a - b);
    }, [gameState?.townTiles]);

    const {
        layouts,
        rowHeight,
        onPlayerBoardsHeightChange,
        handleWidthChange,
        handleLayoutChange,
        isLayoutLocked,
        setIsLayoutLocked,
        resetLayout
    } = useGameLayout(numCards, 'replay');

    // API Calls
    const load = useCallback(async (restart = false) => {
        setIsAutoPlaying(false)
        if (!gameId) return
        try {
            const res = await fetch('/api/replay/start', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ gameId, restart })
            })
            interface ReplayStartResponse {
                currentIndex: number;
                totalActions: number;
                logStrings: string[];
                logLocations: LogLocation[];
                players: string[];
                missingInfo?: MissingInfo;
            }

            if (!res.ok) throw new Error(await res.text())
            const data = await res.json() as ReplayStartResponse

            // Always set players so modal knows how many bonus cards to expect
            setPlayers(data.players)

            if (data.missingInfo) {
                setMissingInfo(data.missingInfo)
                return
            }

            if (!Number.isSafeInteger(data.totalActions) || !Number.isSafeInteger(data.currentIndex)
                || data.currentIndex < 0 || data.currentIndex > data.totalActions) {
                throw new Error('Invalid replay cursor')
            }
            const stateRes = await fetch(`/api/replay/state?gameId=${encodeURIComponent(gameId)}`)
            if (!stateRes.ok) throw new Error(await stateRes.text())
            const stateData = await stateRes.json() as GameState
            setMissingInfo(null)
            setCurrentIndex(data.currentIndex)
            setTotalActions(data.totalActions)
            setLogStrings(data.logStrings)
            setLogLocations(data.logLocations)
            setGameState(stateData)
        } catch (err) {
            console.error("Failed to start replay:", err)
        }
    }, [gameId, setGameState])

    const startReplay = useCallback((restart = false) => run(() => load(restart)), [run, load])
    const handleProvideInfo = (info: unknown): Promise<void> => run(async () => {
        if (!gameId) return
        try {
            const res = await fetch('/api/replay/provide_info', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ gameId, info })
            })
            if (!res.ok) {
                console.error("Failed to provide info")
                return
            }
            await load()
        } catch (err) {
            console.error("Failed to provide info:", err)
        }
    })



    const nextMove = useCallback(() => run(async () => {
        if (!gameId || missingInfo || currentIndex >= totalActions) return
        try {
            const res = await fetch('/api/replay/next', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ gameId })
            })
            if (!res.ok) {
                // Check for structured missing info error (409 Conflict)
                if (res.status === 409) {
                    interface MissingInfoResponse {
                        error: string;
                        type: string;
                        players: string[];
                        round: number;
                        allMissingPasses?: Record<string, string[]>;
                    }
                    const data = await res.json() as MissingInfoResponse;
                    console.error("Missing info detected (structured):", data);

                    const newMissingInfo: MissingInfo = {
                        GlobalBonusCards: false,
                        GlobalScoringTiles: false,
                        BonusCardSelections: {},
                        PlayerFactions: {}
                    };

                    if (data.type === "initial_bonus_card") {
                        const selections: Record<string, boolean> = {};
                        data.players.forEach((p: string) => {
                            selections[p] = true;
                        });
                        newMissingInfo.BonusCardSelections = { 0: selections };
                    } else if (data.type === "pass_bonus_card") {
                        // Use allMissingPasses if available - includes ALL rounds
                        if (data.allMissingPasses && Object.keys(data.allMissingPasses).length > 0) {
                            for (const [roundStr, playerList] of Object.entries(data.allMissingPasses)) {
                                const round = parseInt(roundStr);
                                const selections: Record<string, boolean> = {};
                                playerList.forEach((p: string) => {
                                    selections[p] = true;
                                });
                                newMissingInfo.BonusCardSelections[round] = selections;
                            }
                        } else {
                            // Fallback to single player/round
                            const selections: Record<string, boolean> = {};
                            data.players.forEach((p: string) => {
                                selections[p] = true;
                            });
                            newMissingInfo.BonusCardSelections[data.round || 1] = selections;
                        }
                    }

                    setMissingInfo(newMissingInfo);
                    setIsAutoPlaying(false);
                    return;
                }

                const errText = await res.text()
                // Legacy: Check if it's a missing info error (plain text)
                if (errText.includes("missing info:")) {
                    console.error("Missing info detected (legacy):", errText);

                    const isInitial = errText.includes("initial_bonus_card");
                    const isPass = errText.includes("pass_bonus_card");

                    // Extract players
                    const playersMatch = /\[(.*?)\]/.exec(errText);
                    const playersStr = playersMatch ? playersMatch[1] : "";
                    const missingPlayers = playersStr.includes(",")
                        ? playersStr.split(",").map(s => s.trim())
                        : playersStr.split(" ").map(s => s.trim()).filter(s => s);

                    const newMissingInfo: MissingInfo = {
                        GlobalBonusCards: false,
                        GlobalScoringTiles: false,
                        BonusCardSelections: {},
                        PlayerFactions: {}
                    };

                    if (isInitial) {
                        const selections: Record<string, boolean> = {};
                        newMissingInfo.BonusCardSelections = { 0: selections };
                        missingPlayers.forEach((p: string) => {
                            selections[p] = true;
                        });
                    } else if (isPass) {
                        const selections: Record<string, boolean> = {};
                        newMissingInfo.BonusCardSelections = { 1: selections };
                        missingPlayers.forEach((p: string) => {
                            selections[p] = true;
                        });
                    }

                    setMissingInfo(newMissingInfo);
                    setIsAutoPlaying(false);
                    return;
                }

                console.error("Next move failed:", errText)
                setIsAutoPlaying(false)
                return
            }
            const stateData = await res.json() as GameState
            setGameState(stateData)
            setCurrentIndex(prev => prev + 1)
        } catch (err) {
            console.error("Failed to fetch next move:", err)
            setIsAutoPlaying(false)
        }
    }), [gameId, setGameState, run, missingInfo, currentIndex, totalActions])

    // Auto-play effect
    useEffect(() => {
        if (missingInfo || currentIndex >= totalActions) {
            setIsAutoPlaying(false)
            return
        }
        if (!isAutoPlaying || busy) return
        const timer = setTimeout(nextMove, autoPlaySpeed)
        return () => { clearTimeout(timer) }
    }, [isAutoPlaying, currentIndex, totalActions, nextMove, autoPlaySpeed, busy, missingInfo])

    const jumpTo = useCallback((index: number) => run(async () => {
        if (!gameId || missingInfo || !Number.isSafeInteger(index) || index < 0 || index > totalActions) return
        setIsAutoPlaying(false)
        try {
            const res = await fetch('/api/replay/jump', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ gameId, index })
            })
            if (!res.ok) {
                console.error("Failed to jump")
                return
            }
            const stateData = await res.json() as GameState
            setGameState(stateData)
            setCurrentIndex(index)
        } catch (err) {
            console.error("Failed to jump:", err)
        }
    }), [gameId, setGameState, run, missingInfo, totalActions])

    const prevMove = useCallback(async () => {
        if (!gameId || currentIndex <= 0) return
        await jumpTo(currentIndex - 1)
    }, [gameId, currentIndex, jumpTo])

    // Initial load
    useEffect(() => {
        void startReplay()
    }, [startReplay])

    return (
        <div className="min-h-screen p-4 bg-gray-100">
            {gameState?.phase === GamePhase.End && (
                <EndGameScoring gameState={gameState} />
            )}
            <div className="max-w-[1800px] mx-auto">

                <div className="flex justify-between items-center mb-4">
                    <ReplayControls
                        busy={busy}
                        onStart={startReplay}
                        onNext={nextMove}
                        onPrev={prevMove}
                        onToggleAutoPlay={() => { setIsAutoPlaying(!isAutoPlaying); }}
                        isAutoPlaying={isAutoPlaying}
                        currentIndex={currentIndex}
                        totalActions={totalActions}
                        gameId={gameId ?? ''}
                    />
                    <div className="flex gap-2">
                        <button
                            onClick={() => {
                                // Create a missingInfo with all rounds for manual editing
                                const editMissingInfo: MissingInfo = {
                                    GlobalBonusCards: false,
                                    GlobalScoringTiles: false,
                                    BonusCardSelections: {},
                                    PlayerFactions: {}
                                };
                                // Add all players for rounds 1-5
                                for (let round = 1; round <= 5; round++) {
                                    const selections: Record<string, boolean> = {};
                                    players.forEach(p => { selections[p] = true; });
                                    editMissingInfo.BonusCardSelections[round] = selections;
                                }
                                setMissingInfo(editMissingInfo);
                            }}
                            disabled={busy}
                            className="px-4 py-2 bg-yellow-100 hover:bg-yellow-200 rounded text-sm font-medium text-yellow-800 transition-colors"
                        >
                            Edit Pass Tiles
                        </button>
                        <button
                            onClick={() => { setIsLayoutLocked(!isLayoutLocked) }}
                            className={`px-4 py-2 rounded text-sm font-medium transition-colors ${isLayoutLocked
                                ? 'bg-blue-100 text-blue-700 hover:bg-blue-200'
                                : 'bg-gray-200 text-gray-700 hover:bg-gray-300'
                                }`}
                        >
                            {isLayoutLocked ? 'Unlock Layout' : 'Lock Layout'}
                        </button>
                        <button
                            onClick={resetLayout}
                            className="px-4 py-2 bg-gray-200 hover:bg-gray-300 rounded text-sm font-medium text-gray-700 transition-colors"
                        >
                            Reset Layout
                        </button>
                    </div>
                </div>

                <MissingInfoModal
                    isOpen={missingInfo !== null}
                    missingInfo={missingInfo}
                    players={players}
                    availableBonusCards={availableBonusCardIds}
                    onSubmit={handleProvideInfo}
                    onClose={() => { setMissingInfo(null); }}
                />

                <ResponsiveGridLayout
                    className={`layout ${isLayoutLocked ? 'layout-locked' : ''}`}
                    layouts={layouts}
                    breakpoints={{ lg: 1200, md: 996, sm: 768, xs: 480, xxs: 0 }}
                    cols={{ lg: 24, md: 20, sm: 12, xs: 8, xxs: 4 }}
                    rowHeight={rowHeight}
                    onWidthChange={handleWidthChange}
                    onLayoutChange={handleLayoutChange}
                    isDraggable={!isLayoutLocked}
                    isResizable={!isLayoutLocked}
                    resizeHandles={['e']}
                    draggableHandle=".drag-handle"
                >
                    {/* Summary Bar (resizable grid item) */}
                    <GamePanel key="summary" data-panel="summary"
                        style={{
                            display: 'flex',
                            flexDirection: 'column',
                        }}
                    >
                        <div className="drag-handle">
                            <div className="drag-handle-pill" />
                        </div>
                        <div
                            style={{
                                flex: '1 1 auto',
                                minHeight: 0,
                                overflow: 'hidden',
                                padding: '0.25rem',
                                display: 'flex',
                            }}
                        >
                            {gameState && <PlayerSummaryBar gameState={gameState} />}
                        </div>
                    </GamePanel>

                    {/* Log Viewer */}
                    <GamePanel key="log" data-panel="log" className="flex flex-col">
                        <div className="drag-handle">
                            <div className="drag-handle-pill" />
                        </div>
                        <ReplayLog
                            logStrings={logStrings}
                            logLocations={logLocations}
                            currentIndex={currentIndex}
                            currentRound={gameState?.round.round ?? 0}
                            onLogClick={jumpTo}
                        />
                    </GamePanel>

                    {/* Scoring Tiles */}
                    <GamePanel key="scoring" data-panel="scoring" className="flex flex-col">
                        <div className="drag-handle">
                            <div className="drag-handle-pill" />
                        </div>
                        <div className="flex-1 overflow-auto">
                            <ScoringTiles
                                tiles={
                                    Array.isArray(gameState?.scoringTiles)
                                        ? (gameState.scoringTiles as unknown as number[])
                                        : (gameState?.scoringTiles?.tiles.map(t => t.type) ?? [])
                                }
                                currentRound={gameState?.round.round ?? 1}
                                fireIceFinalScoringSetting={gameState?.fireIceFinalScoringSetting}
                                fireIceFinalScoringTile={gameState?.fireIceFinalScoringTile}
                            />
                        </div>
                    </GamePanel>

                    {/* Main game board */}
                    <GamePanel key="board" data-panel="board" className="flex flex-col">
                        <div className="drag-handle">
                            <div className="drag-handle-pill" />
                        </div>
                        <div className="flex-1 overflow-auto p-4 flex items-center justify-center bg-gray-50">
                            <GameBoard onHexClick={undefined} isReplayMode={true} />
                        </div>
                    </GamePanel>

                    {/* Cult Tracks sidebar */}
                    <GamePanel key="cult" data-panel="cult" className="flex flex-col">
                        <div className="drag-handle">
                            <div className="drag-handle-pill" />
                        </div>
                        <div className="flex-1 overflow-auto p-2">
                            <CultTracks
                                cultPositions={
                                    gameState?.phase === GamePhase.FactionSelection
                                        ? new Map([
                                            [CultType.Fire, []],
                                            [CultType.Water, []],
                                            [CultType.Earth, []],
                                            [CultType.Air, []],
                                        ])
                                        : getCultPositions(gameState)
                                }
                                priestsOnTrack={gameState?.cultTracks?.priestsOnTrack}
                                players={gameState?.players}
                            />
                        </div>
                    </GamePanel>

                    {/* Town Tiles */}
                    <GamePanel key="towns" data-panel="towns" className="flex flex-col">
                        <div className="drag-handle">
                            <div className="drag-handle-pill" />
                        </div>
                        <div className="flex-1 overflow-auto">
                            <TownTiles availableTiles={availableTownTiles} />
                        </div>
                    </GamePanel>

                    {/* Favor Tiles */}
                    <GamePanel key="favor" data-panel="favor" style={{ display: 'flex', flexDirection: 'column' }}>
                        <div className="drag-handle">
                            <div className="drag-handle-pill" />
                        </div>
                        <div className="flex-1 overflow-auto" style={{ flex: 1 }}>
                            <FavorTiles />
                        </div>
                    </GamePanel>

                    {/* Player Boards */}
                    <GamePanel key="playerBoards" data-panel="playerBoards" className="flex flex-col">
                        <div className="drag-handle">
                            <div className="drag-handle-pill" />
                        </div>
                        <div className="flex-1 overflow-hidden">
                            <PlayerBoards isReplayMode={true} onContentHeightChange={onPlayerBoardsHeightChange} />
                        </div>
                    </GamePanel>

                    {/* Passing Tiles (Bonus Cards) */}
                    <GamePanel key="passing" data-panel="passing" style={{ display: 'flex', flexDirection: 'column' }}>
                        <div className="drag-handle">
                            <div className="drag-handle-pill" />
                        </div>
                        <div className="flex-1 overflow-auto" style={{ flex: 1 }}>
                            <PassingTiles
                                availableCards={
                                    gameState?.bonusCards
                                        ? Array.from(new Set([
                                            ...Object.keys(gameState.bonusCards.available).map(Number),
                                            ...Object.values(gameState.bonusCards.playerCards).map(Number),
                                            ...Object.values(gameState.bonusCards.playerExtraCards ?? {}).flatMap((cards) => cards.map(Number)),
                                        ])).sort((a, b) => a - b)
                                        : []
                                }
                                bonusCardCoins={gameState?.bonusCards?.available}
                                bonusCardOwners={
                                    gameState?.bonusCards?.playerCards
                                        ? [
                                            ...Object.entries(gameState.bonusCards.playerCards).map(([pid, card]) => [pid, [card]] as const),
                                            ...Object.entries(gameState.bonusCards.playerExtraCards ?? {}),
                                        ].reduce<Record<string, string>>((acc, [pid, cards]) => {
                                            cards.forEach((card) => {
                                                acc[String(card)] = pid;
                                            });
                                            return acc;
                                        }, {})
                                        : {}
                                }
                                players={gameState?.players}
                                passedPlayers={new Set(gameState?.passOrder ?? [])}
                            />
                        </div>
                    </GamePanel>
                </ResponsiveGridLayout>
            </div>
        </div>
    )
}

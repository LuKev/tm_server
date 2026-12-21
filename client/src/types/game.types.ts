// Shared client-side types for the Rust server protocol in `server/web`

export enum TerrainType {
  Plains = 0,
  Swamp = 1,
  Lake = 2,
  Forest = 3,
  Mountain = 4,
  Wasteland = 5,
  Desert = 6,
  River = 7,
  Ice = 8,
  Volcano = 9,
}

export enum FactionType {
  Unknown = 0,
  Nomads = 1,
  Fakirs = 2,
  ChaosMagicians = 3,
  Giants = 4,
  Swarmlings = 5,
  Mermaids = 6,
  Witches = 7,
  Auren = 8,
  Halflings = 9,
  Cultists = 10,
  Alchemists = 11,
  Darklings = 12,
  Engineers = 13,
  Dwarves = 14,
  Architects = 15,
  Archivists = 16,
  Atlanteans = 17,
  ChashDallah = 18,
  ChildrenOfTheWyrm = 19,
  Conspirators = 20,
  Djinni = 21,
  DynionGeifr = 22,
  Goblins = 23,
  Prospectors = 24,
  TheEnlightened = 25,
  TimeTravelers = 26,
  Treasurers = 27,
  Wisps = 28,
  IceMaidens = 29,
  Yetis = 30,
  Dragonlords = 31,
  Acolytes = 32,
  Shapeshifters = 33,
  Riverwalkers = 34,
  Firewalkers = 35,
  Selkies = 36,
  SnowShamans = 37,
}

export enum BuildingType {
  Dwelling = 0,
  TradingHouse = 1,
  Temple = 2,
  Sanctuary = 3,
  Stronghold = 4,
}

export enum CultType {
  Fire = 0,
  Water = 1,
  Earth = 2,
  Air = 3,
}

export enum PowerActionType {
  Bridge = 0,
  Priest = 1,
  Workers = 2,
  Coins = 3,
  Spade = 4,
  DoubleSpade = 5,
}

export enum FavorTileType {
  Fire3 = 0,
  Water3 = 1,
  Earth3 = 2,
  Air3 = 3,
  Fire2 = 4,
  Water2 = 5,
  Earth2 = 6,
  Air2 = 7,
  Fire1 = 8,
  Water1 = 9,
  Earth1 = 10,
  Air1 = 11,
}

export enum TownTileId {
  Vp5Coins6 = 0,
  Vp6Power8 = 1,
  Vp7Workers2 = 2,
  Vp4Ship1 = 3,
  Vp8Cult1 = 4,
  Vp9Priest1 = 5,
  Vp11 = 6,
  Vp2Cult2 = 7,
}

export interface Resources {
  coins: number
  workers: number
  priests: number
  power: {
    powerI: number
    powerII: number
    powerIII: number
  }
}

export interface HexCoord {
  q: number
  r: number
}

export interface Building {
  ownerPlayerId: string
  faction: FactionType
  type: BuildingType
}

export interface Bridge {
  ownerPlayerId: string
  faction: FactionType
  fromCoord: HexCoord
  toCoord: HexCoord
}

export interface MapHex {
  coord: HexCoord
  terrain: TerrainType
  displayCoord?: string
  building?: Building
  hasTownTile?: boolean
  townTileType?: TownTileId
  townTileOwnerPlayerId?: string
  powerTokenOwnerPlayerId?: string
}

export interface MapState {
  id?: string
  // key: "q,r" string
  hexes: Record<string, MapHex>
  bridges: Bridge[];
}

export interface PlayerState {
  id: string
  name: string
  faction: FactionType
  hasPassed?: boolean
  hasStrongholdAbility?: boolean
  priestCapacity?: number | null
  resources: Resources
  shipping: number
  digging: number
  chashIncomeTrackLevel?: number
  cults: Partial<Record<CultType, number>>
  buildings: Record<string, Building>
  victoryPoints?: number
  VictoryPoints?: number // Deprecated, use victoryPoints
  firewalkersBlockerVp?: number
  keys?: number
  townsFormed?: number
  townTiles?: number[] // Array of TownTileType IDs
  goblinTreasureTokens?: number
  djinniLampTokens?: number
  treasuryCoins?: number
  treasuryWorkers?: number
  treasuryPriests?: number
  unlockedTerrains?: Partial<Record<TerrainType, boolean>>
  Faction?: FactionType | { Type: FactionType }
  specialActionsUsed?: Record<number, boolean>
  options?: PlayerOptions
}

export type LeechAutoMode = 'off' | 'accept_1' | 'accept_2' | 'accept_3' | 'accept_4' | 'decline_vp'

export interface PlayerOptions {
  autoLeechMode: LeechAutoMode
  autoConvertOnPass: boolean
  confirmActions: boolean
  showIncomePreview: boolean
}

interface IncomeResources {
  coins: number
  workers: number
  priests: number
  power: number
}

export interface IncomePreview extends IncomeResources {
  /** Already included in the totals above. */
  cult?: IncomeResources
  spades: number
  powerTokens?: number
}

export enum SpecialActionType {
  AurenCultAdvance = 0,
  WitchesRide = 1,
  AlchemistsConvert = 2,
  SwarmlingsUpgrade = 3,
  ChaosMagiciansDoubleTurn = 4,
  GiantsTransform = 5,
  NomadsSandstorm = 6,
  Water2CultAdvance = 7,
  BonusCardSpade = 8,
  BonusCardCultAdvance = 9,
  MermaidsRiverTown = 10,
  EnlightenedGainPower = 11,
  ConspiratorsSwapFavor = 12,
  ChildrenPlacePowerTokens = 13,
  ProspectorsGainCoins = 14,
  TimeTravelersPowerShift = 15,
  DjinniSwapCults = 16,
  ArchitectsMoveBridge = 17,
  ShapeshiftersShiftTerrain = 18,
  SelkiesStronghold = 19,
}

export interface CultTrackState {
  playerPositions: Record<string, Record<CultType, number>>
  position10Occupied: Record<CultType, string>
  bonusPositionsClaimed: Record<string, Record<CultType, Record<number, boolean>>>
  priestsOnActionSpaces: Record<string, Record<CultType, number>>
  priestsOnTrack: Record<CultType, Record<number, string[]>>
}

export interface RoundState {
  round: number // 1..6
}

export enum GamePhase {
  Setup = 0,
  FactionSelection = 1,
  Income = 2,
  Action = 3,
  Cleanup = 4,
  End = 5,
}

export enum BonusCardType {
  Priest = 0,
  Shipping = 1,
  DwellingVP = 2,
  WorkerPower = 3,
  Spade = 4,
  TradingHouseVP = 5,
  Coins6 = 6,
  CultAdvance = 7,
  StrongholdSanctuaryVP = 8,
  ShippingVP = 9,
}

export interface BonusCardState {
  available: Record<BonusCardType, number>
  playerCards: Record<string, BonusCardType>
  playerExtraCards?: Record<string, BonusCardType[]>
  playerHasCard: Record<string, boolean>
}

export interface ScoringTile {
  type: number
  actionType: number
  actionVP: number
  cultTrack: number
  cultThreshold: number
  cultRewardType: number
  cultRewardAmount: number
}

export interface ScoringTileState {
  tiles: ScoringTile[]
  priestsSent: Record<string, number>
}

export interface FavorTileState {
  available: Record<number, number>
  playerTiles: Record<string, FavorTileType[]>
}

export interface TownTileState {
  available: Record<number, number>
}

export interface GameState {
  id: string
  soloDebugCode?: string
  soloHistory?: { player: string; round: number; text: string }[]
  canUndoSolo?: boolean
  canUndoSoloTurn?: boolean
  canUndoTurn?: boolean
  mapId?: string
  enableFanFactions?: boolean
  enableFireIceFactions?: boolean
  fireIceFinalScoringSetting?: 'off' | 'on' | 'random'
  fireIceFinalScoringTile?: 'distance' | 'stronghold_sanctuary' | 'edge' | 'cluster' | ''
  revision?: number
  phase: GamePhase
  setupMode?: 'snellman' | 'auction' | 'fast_auction'
  setupSubphase?: string
  setupDwellingOrder?: string[]
  setupDwellingIndex?: number
  setupBonusOrder?: string[]
  setupBonusIndex?: number
  players: Record<string, PlayerState>
  turnOrder: string[]
  passOrder?: string[]
  currentTurn: number
  map: MapState
  round: RoundState
  started: boolean
  finished: boolean
  scoringTiles?: ScoringTileState
  townTiles?: TownTileState
  favorTiles?: FavorTileState
  bonusCards?: BonusCardState
  finalScoring?: Record<string, PlayerFinalScore>
  powerActions?: PowerActionState
  cultTracks?: CultTrackState
  pendingLeechOffers?: Record<string, unknown[]>
  pendingTownFormations?: Record<string, unknown[]>
  pendingSpades?: Record<string, number>
  pendingSpadeBuildAllowed?: Record<string, boolean>
  pendingCultRewardSpades?: Record<string, number>
  pendingFavorTileSelection?: unknown
  pendingHalflingsSpades?: unknown
  pendingDarklingsPriestOrdination?: unknown
  pendingCultistsCultSelection?: unknown
  pendingTownCultTopChoice?: unknown
  pendingDecision?: Record<string, unknown> | null
  auctionState?: AuctionState | null
  turnTimer?: TurnTimerState | null
  nextRoundIncome?: Record<string, IncomePreview> | null
}

export interface PowerActionState {
  UsedActions: Record<number, boolean>
}

export interface PlayerFinalScore {
  playerId: string
  playerName: string
  baseVp: number
  areaVp: number
  fireIceVp: number
  fireIceMetricValue: number
  cultVp: number
  resourceVp: number
  totalVp: number
  largestAreaSize: number
  totalResourceValue: number
}

export interface AuctionState {
  active: boolean
  mode: 'auction' | 'fast_auction'
  nominationPhase: boolean
  currentBidder: string
  currentBidderIndex: number
  nominationsComplete: number
  nominationOrder: string[]
  currentBids: Record<string, number>
  factionHolders: Record<string, string>
  seatOrder: string[]
  playerHasFaction: Record<string, boolean>
  fastSubmitted: Record<string, boolean>
  fastBids: Record<string, Record<string, number>>
}

export interface TurnTimerPlayerState {
  remainingMs: number
  isActive: boolean
}

export interface TurnTimerState {
  initialTimeMs: number
  incrementMs: number
  serverNowMs: number
  activePlayerIds: string[]
  players: Record<string, TurnTimerPlayerState>
}

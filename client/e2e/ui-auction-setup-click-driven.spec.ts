import { expect, test, type Browser, type Page } from '@playwright/test'
import { BASE_GAME_MAP } from '../src/data/baseGameMap'
import { FactionType, TerrainType } from '../src/types/game.types'
import { realServerWsURL } from './support/realServerConfig'
import { loadRealServerGamePage, primeRealServerPage } from './support/realServerPage'
import { clickByTestId, clickHex } from './support/uiInteractions'
import { WsBot, type JsonObject } from './support/wsBot'

async function fetchGameState(
  observer: WsBot,
  gameID: string,
  playerID: string,
  timeoutMs = 10_000,
  forceRefresh = false,
): Promise<JsonObject> {
  const existing = observer.getState(gameID)
  if (!forceRefresh && existing) return existing
  observer.send('get_game_state', { gameID, playerID })
  const msg = await observer.waitForType('game_state_update', timeoutMs)
  const state = observer.getState(gameID)
  if (state) return state
  return (msg.payload ?? {}) as JsonObject
}

async function waitForRevisionViaFetch(
  observer: WsBot,
  gameID: string,
  playerID: string,
  minRevision: number,
  timeoutMs = 20_000,
): Promise<JsonObject> {
  const current = observer.getState(gameID)
  if (current && Number(current.revision ?? -1) >= minRevision) {
    return current
  }
  if (!current) {
    observer.send('get_game_state', { gameID, playerID })
  }
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    await observer.waitForType('game_state_update', Math.min(1_000, deadline - Date.now())).catch(() => null)
    const latest = observer.getState(gameID)
    const revision = Number((latest ?? {}).revision ?? -1)
    if (latest && revision >= minRevision) {
      return latest
    }
  }
  observer.send('get_game_state', { gameID, playerID })
  await observer.waitForType('game_state_update', 2_000).catch(() => null)
  const refreshed = observer.getState(gameID)
  const refreshedRevision = Number((refreshed ?? {}).revision ?? -1)
  if (refreshed && refreshedRevision >= minRevision) {
    return refreshed
  }
  throw new Error(`timeout waiting for revision >= ${String(minRevision)} for game=${gameID}`)
}

async function openPlayerGamePage(browser: Browser, gameID: string, playerId: string): Promise<Page> {
  const context = await browser.newContext()
  const page = await context.newPage()
  await primeRealServerPage(page, playerId, { disableExpectedRevision: true })
  await loadRealServerGamePage(page, gameID, playerId)
  return page
}

function auctionSetupTitle(setupMode: 'auction' | 'fast_auction'): RegExp {
  return setupMode === 'auction' ? /Auction Setup/ : /Fast Auction Setup/
}

async function waitForAuctionSetupPanel(
  page: Page,
  setupMode: 'auction' | 'fast_auction',
  timeoutMs = 8_000,
): Promise<void> {
  const byTestId = page.getByTestId('auction-setup-panel')
  const byHeading = page.getByRole('heading', { name: auctionSetupTitle(setupMode) })
  try {
    await byTestId.waitFor({ state: 'visible', timeout: timeoutMs })
    return
  } catch {
    // no-op, fall back to heading
  }
  await byHeading.waitFor({ state: 'visible', timeout: timeoutMs })
}

async function clickSetupBonusCardUntilRevisionAdvances(
  page: Page,
  observer: WsBot,
  gameID: string,
  observerPlayerID: string,
  revision: number,
): Promise<number> {
  const getAvailableCards = (state: JsonObject): number[] => {
    const rawAvailable = ((state.bonusCards ?? {}) as JsonObject).available
    if (!rawAvailable || typeof rawAvailable !== 'object') {
      return []
    }
    return Object.keys(rawAvailable)
      .map((id) => Number(id))
      .filter((id) => Number.isFinite(id) && Number.isInteger(id))
      .sort((a, b) => a - b)
  }

  let loops = 0
  let lastError: string | null = null

  while (loops < 2) {
    loops++
    const state = observer.getState(gameID) ?? (await fetchGameState(observer, gameID, observerPlayerID, 5_000))
    const candidates = getAvailableCards(state)
    if (candidates.length === 0) {
      throw new Error(`failed to select setup bonus card: no available bonus cards in state for revision ${revision}`)
    }

    let clicked = false
    for (const cardId of candidates) {
      const locator = page.getByTestId(`setup-bonus-card-${String(cardId)}`)
      const visible = await locator.isVisible().catch(() => false)
      const enabled = await locator.isEnabled().catch(() => false)
      if (!visible || !enabled) continue
      await locator.click()
      clicked = true
      const next = await waitForRevisionViaFetch(observer, gameID, observerPlayerID, revision + 1, 4_000).catch(() => null)
      if (next) {
        return Number(next.revision ?? revision + 1)
      }
      const err = await page.getByTestId('action-error-message').textContent().catch(() => null)
      if (err && err.trim() !== '') {
        lastError = err.trim()
        continue
      }
      // If no action-error appears, keep a more specific trace for diagnostics.
      lastError = `no revision progression after clicking bonus card ${cardId} while available cards are [${candidates.join(', ')}]`
    }
    if (!clicked) {
      // Fall back to scanning rendered buttons in case the available map is
      // out of sync with client rendering.
      const fallbackButtons = page.locator('[data-testid^="setup-bonus-card-"]')
      const count = await fallbackButtons.count()
      for (let i = 0; i < count; i++) {
        const b = fallbackButtons.nth(i)
        const visible = await b.isVisible().catch(() => false)
        const enabled = await b.isEnabled().catch(() => false)
        if (!visible || !enabled) continue
        const testId = await b.getAttribute('data-testid').catch(() => null)
        await b.click()
        const next = await waitForRevisionViaFetch(observer, gameID, observerPlayerID, revision + 1, 4_000).catch(() => null)
        if (next) {
          return Number(next.revision ?? revision + 1)
        }
        const fallbackErr = await page.getByTestId('action-error-message').textContent().catch(() => null)
        if (fallbackErr && fallbackErr.trim() !== '') {
          lastError = fallbackErr.trim()
          continue
        }
        lastError = `no revision progression after clicking ${String(testId ?? 'unknown setup bonus button')}`
      }
    }
  }
  throw new Error(lastError ? `failed to select setup bonus card: ${lastError}` : 'failed to select setup bonus card')
}

async function resolveLobbyGameIDFromPage(page: Page, gameName: string): Promise<string> {
  const gameID = await page.waitForFunction((targetGameName) => {
    const buttons = Array.from(document.querySelectorAll<HTMLElement>('[data-testid^="lobby-start-"]'))
    for (const button of buttons) {
      const rowText = button.parentElement?.parentElement?.textContent ?? ''
      if (!rowText.includes(targetGameName)) continue
      const testId = button.dataset.testid ?? ''
      if (!testId.startsWith('lobby-start-')) continue
      return testId.replace('lobby-start-', '')
    }
    return null
  }, gameName, { timeout: 15_000 })
    .then((handle) => handle.jsonValue())

  const resolvedGameID = typeof gameID === 'string' ? gameID : ''
  if (resolvedGameID === '') {
    throw new Error(`could not resolve lobby game id for ${gameName}`)
  }
  return resolvedGameID
}

function terrainForFaction(faction: string): TerrainType | null {
  const normalized = String(faction)
  const factionType = Number.isInteger(Number(normalized)) ? Number(normalized) : normalized

  switch (factionType) {
    case 'Halflings':
    case FactionType.Halflings:
    case 'Cultists':
    case FactionType.Cultists:
      return TerrainType.Plains
    case 'Alchemists':
    case FactionType.Alchemists:
    case 'Darklings':
    case FactionType.Darklings:
      return TerrainType.Swamp
    case 'Mermaids':
    case FactionType.Mermaids:
    case 'Swarmlings':
    case FactionType.Swarmlings:
      return TerrainType.Lake
    case 'Witches':
    case FactionType.Witches:
    case 'Auren':
    case FactionType.Auren:
      return TerrainType.Forest
    case 'Engineers':
    case FactionType.Engineers:
    case 'Dwarves':
    case FactionType.Dwarves:
      return TerrainType.Mountain
    case 'Giants':
    case FactionType.Giants:
    case 'ChaosMagicians':
    case FactionType.ChaosMagicians:
      return TerrainType.Wasteland
    case 'Nomads':
    case FactionType.Nomads:
    case 'Fakirs':
    case FactionType.Fakirs:
      return TerrainType.Desert
    default:
      return null
  }
}

function directNeighborsOf(q: number, r: number): Set<string> {
  const deltas = [
    { dq: 1, dr: 0 },
    { dq: 1, dr: -1 },
    { dq: 0, dr: -1 },
    { dq: -1, dr: 0 },
    { dq: -1, dr: 1 },
    { dq: 0, dr: 1 },
  ]
  const out = new Set<string>()
  for (const d of deltas) {
    out.add(`${String(q + d.dq)},${String(r + d.dr)}`)
  }
  return out
}

function setupDwellingCandidateOrder(state: JsonObject, playerID: string): Array<{ q: number; r: number }> {
  const players = (state.players ?? {}) as Record<string, JsonObject>
  const player = (players[playerID] ?? {}) as JsonObject
  const faction = String(player.faction ?? '')
  const terrain = terrainForFaction(faction)
  if (terrain === null) {
    return BASE_GAME_MAP.map((h) => ({ q: h.coord.q, r: h.coord.r }))
  }

  const hexes = ((state.map ?? {}) as JsonObject).hexes as Record<string, JsonObject> | undefined
  if (!hexes) {
    return BASE_GAME_MAP.map((h) => ({ q: h.coord.q, r: h.coord.r }))
  }

  const emptyHome: Array<{ q: number; r: number }> = []
  const playerBuildings: Array<{ q: number; r: number }> = []
  for (const [key, hex] of Object.entries(hexes)) {
    const hexTerrain = Number(hex.terrain ?? -1)
    const building = (hex.building ?? null) as JsonObject | null
    if (building && String(building.ownerPlayerId ?? '') === playerID) {
      const [qS, rS] = key.split(',')
      playerBuildings.push({ q: Number(qS), r: Number(rS) })
    }
    if (hexTerrain === terrain && !building) {
      const [qS, rS] = key.split(',')
      emptyHome.push({ q: Number(qS), r: Number(rS) })
    }
  }

  if (playerBuildings.length === 0) {
    return emptyHome
  }

  const preferred = new Set<string>()
  for (const b of playerBuildings) {
    for (const n of directNeighborsOf(b.q, b.r)) {
      preferred.add(n)
    }
  }

  const prioritized = emptyHome.filter((h) => preferred.has(`${String(h.q)},${String(h.r)}`))
  const fallback = emptyHome.filter((h) => !preferred.has(`${String(h.q)},${String(h.r)}`))
  return [...prioritized, ...fallback]
}

async function clickFirstLegalHexUntilRevisionIncrements(
  page: Page,
  observer: WsBot,
  gameID: string,
  observerPlayerID: string,
  revision: number,
  state: JsonObject,
  actorID: string,
): Promise<number> {
  const candidates = setupDwellingCandidateOrder(state, actorID)
  const fallback = BASE_GAME_MAP.map((hex) => ({ q: hex.coord.q, r: hex.coord.r }))
  const seen = new Set<string>()
  const maxAttempts = candidates.length + fallback.length + 8

  let attempts = 0
  for (const hex of [...candidates, ...fallback]) {
    if (attempts >= maxAttempts) break
    attempts += 1
    const key = `${String(hex.q)},${String(hex.r)}`
    if (seen.has(key)) continue
    seen.add(key)
    await clickHex(page, hex.q, hex.r)
    const next = await waitForRevisionViaFetch(observer, gameID, observerPlayerID, revision + 1, 450).catch(() => null)
    const nextRevision = Number((next ?? {}).revision ?? revision)
    if (nextRevision > revision) {
      return nextRevision
    }
  }
  const error = `failed to find a legal setup dwelling hex for ${actorID} (revision=${String(revision)}, attempts=${String(attempts)}, candidateCount=${String(candidates.length)}, fallbackCount=${String(fallback.length)})`
  throw new Error(error)
}

async function runAuctionToActionPhase(
  browser: Browser,
  hostPage: Page,
  setupMode: 'auction' | 'fast_auction',
): Promise<void> {
  const wsURL = realServerWsURL()
  const runId = String(Math.floor(Math.random() * 10_000))
  const prefix = setupMode === 'fast_auction' ? 'fa' : 'au'
  const hostName = `${prefix}h${runId}`
  const joiners = [`${prefix}p2${runId}`, `${prefix}p3${runId}`, `${prefix}p4${runId}`]
  const gameName = `e2e-${setupMode}-${runId}`
  await hostPage.addInitScript(() => {
    ;(window as Window & { __TM_DISABLE_EXPECTED_REVISION__?: boolean }).__TM_DISABLE_EXPECTED_REVISION__ = true
  })
  await hostPage.goto('/')
  await expect(hostPage.getByTestId('lobby-screen')).toBeVisible()
  await hostPage.getByTestId('lobby-player-name').fill(hostName)
  await hostPage.getByTestId('lobby-game-name').fill(gameName)
  await hostPage.getByTestId('lobby-max-players').selectOption('4')
  await hostPage.getByTestId('lobby-randomize-turn-order').uncheck()
  await hostPage.getByTestId('lobby-setup-mode').selectOption(setupMode)
  await hostPage.getByTestId('lobby-create-game').click()

  const gameID = await resolveLobbyGameIDFromPage(hostPage, gameName)
  const startBtn = hostPage.getByTestId(`lobby-start-${gameID}`)

  const joinBots = new Map<string, WsBot>()
  const observer = await WsBot.connect(wsURL)
  try {
    for (const playerId of joiners) {
      const bot = await WsBot.connect(wsURL)
      joinBots.set(playerId, bot)
      bot.send('join_game', { id: gameID, name: playerId })
      const joinResult = await bot.waitForAnyType(['game_joined', 'error'], 15_000)
      const joinType = String(joinResult.type ?? '')
      if (joinType !== 'game_joined') {
        throw new Error(`join_game failed for ${playerId}: ${JSON.stringify(joinResult.payload ?? {})}`)
      }
    }

    await expect(startBtn).toBeEnabled({ timeout: 15_000 })
    await startBtn.click()
    await expect(hostPage).toHaveURL(new RegExp(`/game/${gameID}$`))
    await waitForAuctionSetupPanel(hostPage, setupMode)

    const initial = await fetchGameState(observer, gameID, hostName, 15_000)
    let revision = Number(initial.revision ?? 0)
    const withActorPage = async <T>(playerID: string, action: (page: Page) => Promise<T>): Promise<T> => {
      const actorPage = await openPlayerGamePage(browser, gameID, playerID)
      try {
        return await action(actorPage)
      } finally {
        await actorPage.context().close()
      }
    }

    let guard = 0
    while (guard < 300) {
      guard++
      const state = await fetchGameState(observer, gameID, hostName, 10_000, true)
      revision = Number(state.revision ?? revision)

      const phase = Number(state.phase ?? -1)
      if (phase === 3) break

      const setupSubphase = String(state.setupSubphase ?? '')
      const setupDwellingOrder = (state.setupDwellingOrder ?? []) as string[]
      const setupBonusOrder = (state.setupBonusOrder ?? []) as string[]
      const setupDwellingIndex = Number(state.setupDwellingIndex ?? 0)
      const setupBonusIndex = Number(state.setupBonusIndex ?? 0)
      const pendingDecision = (state.pendingDecision ?? {}) as JsonObject
      const pendingType = String(pendingDecision.type ?? '')
      const pendingPlayerId = String(
        pendingDecision.playerId ?? ((state.auctionState ?? {}) as JsonObject).currentBidder ?? '',
      )
      if (phase === 1) {
        const actorId = pendingPlayerId
        if (!actorId) throw new Error('missing pending auction player id')

        if (pendingType === 'auction_nomination') {
          let advanced = false
          await withActorPage(actorId, async (actorPage) => {
            await waitForAuctionSetupPanel(actorPage, setupMode, 8_000)
            const options = actorPage.locator('[data-testid^="auction-nominate-"]')
            await expect
              .poll(async () => options.count(), { timeout: 8_000 })
              .toBeGreaterThan(0)
            const count = await options.count()
            for (let i = 0; i < count; i++) {
              const option = options.nth(i)
              const visible = await option.isVisible().catch(() => false)
              const enabled = await option.isEnabled().catch(() => false)
              if (!visible || !enabled) continue
              await option.click()
              const next = await waitForRevisionViaFetch(observer, gameID, hostName, revision + 1, 1_500).catch(() => null)
              if (next) {
                revision = Number(next.revision ?? revision + 1)
                advanced = true
                break
              }
            }
          })
          if (!advanced) {
            throw new Error(`failed to make progress on auction nomination for ${actorId}`)
          }
          continue
        } else if (pendingType === 'auction_bid') {
          const auctionState = (state.auctionState ?? {}) as JsonObject
          const currentBids = (auctionState.currentBids ?? {}) as Record<string, number>
          const factionHolders = (auctionState.factionHolders ?? {}) as Record<string, string>

          const desiredFactions = Object.keys(currentBids).sort((a, b) => {
            const holderA = String(factionHolders[a] ?? '')
            const holderB = String(factionHolders[b] ?? '')
            const aFree = holderA === '' ? 0 : 1
            const bFree = holderB === '' ? 0 : 1
            if (aFree !== bFree) return aFree - bFree
            return a.localeCompare(b)
          })
          let advanced = false
          await withActorPage(actorId, async (actorPage) => {
            await waitForAuctionSetupPanel(actorPage, setupMode, 8_000)
            const bids = actorPage.locator('[data-testid^="auction-bid-input-"]')
            await expect
              .poll(async () => bids.count(), { timeout: 8_000 })
              .toBeGreaterThan(0)
            const count = await bids.count()
            for (const factionName of desiredFactions) {
              const input = actorPage.getByTestId(`auction-bid-input-${factionName}`).first()
              const visible = await input.isVisible().catch(() => false)
              const enabled = await input.isEnabled().catch(() => false)
              if (!visible || !enabled) continue
              const currentBid = Number(currentBids[factionName] ?? 0)
              const holder = String(factionHolders[factionName] ?? '')
              if (holder !== '' && holder !== actorId && currentBid >= 40) continue
              const bidValue = holder !== '' && holder !== actorId ? 1 : 0
              await input.fill(String(bidValue))
              const submit = actorPage.getByTestId(`auction-bid-submit-${factionName}`).first()
              const submitVisible = await submit.isVisible().catch(() => false)
              const submitEnabled = await submit.isEnabled().catch(() => false)
              if (!submitVisible || !submitEnabled) continue
              await submit.click()
              const next = await waitForRevisionViaFetch(observer, gameID, hostName, revision + 1, 1_500).catch(() => null)
              if (next) {
                revision = Number(next.revision ?? revision + 1)
                advanced = true
                break
              }
              const err = await actorPage.getByTestId('action-error-message').textContent().catch(() => null)
              if (err && err.trim() !== '') {
              }
            }
            if (!advanced && count > 0) {
              for (let i = 0; i < count; i++) {
                const input = bids.nth(i)
                const visible = await input.isVisible().catch(() => false)
                const enabled = await input.isEnabled().catch(() => false)
                if (!visible || !enabled) continue
                const inputId = await input.getAttribute('data-testid')
                if (!inputId) continue
                const suffix = inputId.replace('auction-bid-input-', '')
                const submit = actorPage.getByTestId(`auction-bid-submit-${suffix}`).first()
                const submitVisible = await submit.isVisible().catch(() => false)
                const submitEnabled = await submit.isEnabled().catch(() => false)
                if (!submitVisible || !submitEnabled) continue
                await submit.click()
                const next = await waitForRevisionViaFetch(observer, gameID, hostName, revision + 1, 1_500).catch(() => null)
                if (next) {
                  revision = Number(next.revision ?? revision + 1)
                  advanced = true
                  break
                }
              }
            }
          })
          if (!advanced) {
            const auctionState = (state.auctionState ?? {}) as JsonObject
            throw new Error(`failed to make progress on auction bid for ${actorId}`)
          }
          continue
        } else if (pendingType === 'fast_auction_bid_matrix') {
          await withActorPage(actorId, async (actorPage) => {
            await waitForAuctionSetupPanel(actorPage, setupMode, 8_000)
            const inputs = actorPage.locator('[data-testid^="fast-auction-bid-input-"]')
            await expect
              .poll(async () => inputs.count(), { timeout: 8_000 })
              .toBeGreaterThan(0)
            const count = await inputs.count()
            for (let i = 0; i < count; i++) {
              await inputs.nth(i).fill(String((i + 1) * 2))
            }
            await clickByTestId(actorPage, 'fast-auction-submit')
            const next = await waitForRevisionViaFetch(observer, gameID, hostName, revision + 1, 15_000)
            revision = Number(next.revision ?? revision + 1)
          })
          continue
        } else {
          throw new Error(`unexpected pending auction decision: ${pendingType}`)
        }
      }

      if (phase === 0 && setupSubphase === 'dwellings') {
        const order = (state.setupDwellingOrder ?? []) as string[]
        const idx = Number(state.setupDwellingIndex ?? 0)
        const actorId = order[idx] ?? ''
        if (!actorId) throw new Error('missing setup dwelling actor id')
        await withActorPage(actorId, async (actorPage) => {
          revision = await clickFirstLegalHexUntilRevisionIncrements(actorPage, observer, gameID, hostName, revision, state, actorId)
        })
        continue
      }

      if (phase === 0 && setupSubphase === 'bonus_cards') {
        const actorId = pendingPlayerId
        if (!actorId) throw new Error('missing setup bonus actor id')
        await withActorPage(actorId, async (actorPage) => {
          await actorPage.locator('[data-testid^="setup-bonus-card-"]').first().waitFor({ state: 'visible', timeout: 8_000 })
          revision = await clickSetupBonusCardUntilRevisionAdvances(actorPage, observer, gameID, hostName, revision)
        })
        continue
      }

      const next = await waitForRevisionViaFetch(observer, gameID, hostName, revision + 1, 15_000)
      revision = Number(next.revision ?? revision + 1)
    }

    if (guard >= 300) throw new Error(`${setupMode} setup flow exceeded guard`)
    const finalState = observer.getState(gameID)
    expect(Number((finalState ?? {}).phase ?? -1)).toBe(3)
  } finally {
    observer.close()
    for (const bot of joinBots.values()) bot.close()
  }
}

test('solo engine starts, responds to a dwelling and resumes after reload', async ({ page }) => {
  await playSolo(page, false)
})

test.describe('solo on iPad', () => {
  test.use({ viewport: { width: 820, height: 1180 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 })
  test('sealed bids, bot activity, rotation and takeback across reload', async ({ page }) => {
    await page.goto('/')
    await page.getByTestId('lobby-player-name').fill('Tablet')
    const section = page.getByRole('region', { name: 'Play against the engine' })
    await section.getByLabel('Faction assignment').selectOption('fast')
    await section.getByLabel('First faction').selectOption('Darklings')
    await section.getByLabel('Second faction').selectOption('Witches')
    await section.getByRole('button', { name: /Strong player/ }).tap()
    const submit = page.getByTestId('fast-auction-submit')
    await expect(submit).toBeVisible({ timeout: 20000 })
    await expectPhoneWidth(page)
    await page.getByLabel('Bid for Darklings').fill('40')
    await page.getByLabel('Bid for Witches').fill('0')
    await submit.tap()
    await expect(page.getByTestId('auction-setup-panel')).toHaveCount(0)
    const id = new URL(page.url()).pathname.split('/').pop()
    if (!id) throw new Error('missing solo ID')
    const observer = await WsBot.connect(realServerWsURL())
    try {
      const read = () => fetchGameState(observer, id, 'Tablet', 10000, true)
      const initial = await read()
      expect(initial.turnOrder).toEqual(['Tablet', 'Strong player'])
      expect(initial.players).toMatchObject({ Tablet: { faction: FactionType.Darklings, victoryPoints: 0, options: { autoLeechMode: 'accept_1' } } })
      const [home] = setupDwellingCandidateOrder(initial, 'Tablet')
      await page.setViewportSize({ width: 1180, height: 820 })
      const nav = page.getByRole('navigation', { name: 'Game sections' })
      await nav.getByText('Map').tap()
      await expectPhoneWidth(page)
      await page.getByRole('button', { name: 'Enlarge map' }).tap()
      await expect.poll(async () => (await page.getByTestId('hex-grid-canvas').boundingBox())?.width).toBeGreaterThan(1180)
      await page.getByRole('button', { name: 'Fit map' }).tap()
      await clickHex(page, home.q, home.r, true)
      const log = page.getByRole('button', { name: /Game log/ })
      await expect(log).toContainText(/Bot · Placed dwelling at [A-I]\d+/)
      await expect(log).toBeInViewport()
      await page.reload()
      await log.tap()
      const entries = page.getByTestId('solo-history-content')
      await expect(entries).toContainText('Won Darklings at 0 VP')
      await expect(entries.getByText(/Placed dwelling/)).toHaveCount(3)
      await page.getByRole('button', { name: 'Close Game log' }).tap()
      await page.getByRole('button', { name: 'Undo', exact: true }).tap()
      await expect.poll(async () => (await read()).setupDwellingIndex).toBe(0)
      await expect(log).not.toContainText('Placed dwelling')
      await expect(page.getByRole('button', { name: 'Undo', exact: true })).toHaveCount(0)
      await clickHex(page, home.q, home.r, true)
      await expect(log).toContainText('Placed dwelling')
      await page.setViewportSize({ width: 820, height: 1180 })
      await expectPhoneWidth(page)
    } finally {
      observer.close()
    }
  })
})

test.describe('solo on a phone', () => {
  test.use({ viewport: { width: 360, height: 800 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 })
  test('tap to set up, rotate, resume and finish six rounds', async ({ page }) => {
    await playSolo(page, true)
  })
})

async function expectPhoneWidth(page: Page) {
  const width = page.viewportSize()?.width
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth)).toBe(width)
}

async function playSolo(page: Page, touch: boolean) {
  await page.goto('/')
  const section = page.getByRole('region', { name: 'Play against the engine' })
  const level = section.getByRole('button', { name: /Expert/ })
  await expect(level).toBeDisabled()
  await page.getByTestId('lobby-player-name').fill('SoloPlayer')
  for (const name of ['Apprentice', 'Good player', 'Strong player', 'Expert']) {
    await expect(section.getByRole('button', { name: new RegExp(name) })).toBeEnabled()
  }
  await expect(section.getByRole('button', { name: /Master/ })).toBeDisabled()
  await section.getByLabel('First player').selectOption(touch ? 'human' : 'bot')
  await section.getByLabel('Your faction').selectOption('Darklings')
  await expect(section.getByLabel('Computer faction').locator('option[value="Alchemists"]')).toHaveJSProperty('disabled', true)
  await section.getByLabel('Computer faction').selectOption('Witches')
  if (touch) {
    await expectPhoneWidth(page)
    await level.tap()
  } else await level.click()
  await expect(page).toHaveURL(/\/game\/solo-[a-f0-9]+$/)
  await expect(page.getByTestId('hex-grid-canvas')).toBeVisible()
  const nav = page.getByRole('navigation', { name: 'Game sections' })
  if (touch) {
    await expectPhoneWidth(page)
    await nav.getByText('Map').tap()
    await expect(page.getByTestId('hex-grid-canvas')).toBeInViewport()
    await page.getByRole('button', { name: 'Enlarge map' }).tap()
    await expect.poll(async () => (await page.getByTestId('hex-grid-canvas').boundingBox())?.width).toBeGreaterThan(600)
    await expectPhoneWidth(page)
  }
  const id = new URL(page.url()).pathname.split('/').pop()
  if (!id) throw new Error('missing solo ID')
  const observer = await WsBot.connect(realServerWsURL())
  try {
    const read = async (): Promise<JsonObject> => fetchGameState(observer, id, 'SoloPlayer', 10000, true)
    const initial = await read()
    expect(initial.botSimulations).toBe(256)
    expect(initial.soloDebugCode).toMatch(/^[a-f0-9]{12}$/)
    await expect(page.getByText(`Debug code: ${String(initial.soloDebugCode)}`)).toBeVisible()
    expect(initial.turnOrder).toEqual(touch ? ['SoloPlayer', 'Expert'] : ['Expert', 'SoloPlayer'])
    await expect(page.getByTestId('player-summary-bar')).toContainText('Darklings')
    await expect(page.getByTestId('player-summary-bar')).toContainText('Witches')
    let state = initial
    while (state.setupSubphase === 'dwellings') {
      const index = Number(state.setupDwellingIndex)
      const [home] = setupDwellingCandidateOrder(state, 'SoloPlayer')
      await clickHex(page, home.q, home.r, touch)
      await expect.poll(async () => Number((await read()).setupDwellingIndex)).toBeGreaterThan(index)
      state = await read()
    }
    expect(state.setupSubphase).toBe('bonus_cards')
    const bonus = page.locator('[data-testid^="setup-bonus-card-"]').first()
    if (touch) {
      await expect(bonus).toBeInViewport()
      await bonus.tap()
    } else await bonus.click()
    await expect.poll(async () => (await read()).phase).toBe(3)
    if (touch) {
      const before = await read()
      await nav.getByRole('button', { name: 'Convert' }).tap()
      await page.getByRole('button', { name: 'Increase quantity' }).tap()
      await expect(page.getByTestId('exchange-worker_to_coin')).toContainText('×2')
      await page.getByTestId('exchange-worker_to_coin').tap()
      await expect.poll(async () => Number((await read()).revision)).toBeGreaterThan(Number(before.revision))
      const firstExchange = await read()
      await page.getByTestId('exchange-priest_to_worker').tap()
      await expect.poll(async () => Number((await read()).revision)).toBeGreaterThan(Number(firstExchange.revision))
      await page.getByTestId('conversion-menu').getByRole('button', { name: 'Undo turn' }).tap()
      await expect.poll(async () => (await read()).players).toEqual(before.players)
      await expect.poll(async () => (await read()).soloHistory).toEqual(before.soloHistory)
      await expect(page.getByTestId('conversion-menu')).not.toBeVisible()
      await nav.getByRole('button', { name: 'Convert' }).tap()
      await page.getByRole('button', { name: 'Increase quantity' }).tap()
      await page.getByTestId('exchange-worker_to_coin').tap()
      await expect.poll(async () => (await read()).players).toEqual(firstExchange.players)
      await page.getByRole('button', { name: 'Done', exact: true }).tap()
      const log = page.getByRole('button', { name: /Game log/ })
      await log.tap()
      await expect(page.getByTestId('solo-history-content')).toContainText('Converted workers → coins ×2')
      await page.getByRole('button', { name: 'Close Game log' }).tap()
      await page.getByRole('button', { name: 'Undo', exact: true }).tap()
      await expect.poll(async () => (await read()).players).toEqual(before.players)
      await log.tap()
      await expect(page.getByTestId('solo-history-content')).not.toContainText('Converted workers')
      await page.getByRole('button', { name: 'Close Game log' }).tap()
      await page.getByRole('button', { name: 'Fit map' }).tap()
      await page.setViewportSize({ width: 800, height: 360 })
      await expectPhoneWidth(page)
      await nav.getByText('Players').tap()
      await expect(page.getByTestId('player-boards')).toBeInViewport()
      await page.setViewportSize({ width: 390, height: 844 })
      await expectPhoneWidth(page)
      await nav.getByText('Players').tap()
      const conversion = page.getByTestId('player-SoloPlayer-conversion-worker_to_coin')
      await conversion.scrollIntoViewIfNeeded()
      await expect(conversion).toBeInViewport({ ratio: 0.95 })
      await nav.getByText('Cults').tap()
      await expect(page.getByTestId('cult-tracks')).toBeInViewport({ ratio: 0.9 })
      await nav.getByText('Tiles').tap()
      await expect(page.locator('[data-panel="towns"]')).toBeInViewport()
    }
    await page.reload()
    await expect(page.getByTestId('hex-grid-canvas')).toBeVisible()
    if (touch) {
      let passes = 0
      let undidPass = false
      for (let step = 0; step < 60; step++) {
        const current = await read()
        if (current.finished) break
        const decision = current.pendingDecision as JsonObject | undefined
        if (decision?.type === 'leech_offer') {
          await page.getByTestId('leech-offer-0-decline').tap()
        } else if (current.pendingTurnConfirmationPlayerId === 'SoloPlayer') {
          if (!undidPass && passes === 1) {
            await page.getByTestId('turn-end-undo').tap()
            await expect(page.getByTestId('turn-end-confirm')).toHaveCount(0)
            await expect.poll(async () => (await read()).pendingTurnConfirmationPlayerId).toBe('')
            undidPass = true
            passes--
          } else {
            await page.getByTestId('turn-end-confirm').tap()
          }
        } else {
          await nav.getByText('Cards').tap()
          const cards = page.locator('[data-testid^="passing-card-"]:enabled:not([aria-label*="held by"])')
          if (passes === 5) {
            await expect(cards).toHaveCount(0)
            await nav.getByText('Turn').tap()
            await page.getByTestId('pass-without-card').tap()
          } else {
            await expect(cards).toHaveCount(3)
            await expect(cards.first()).toBeInViewport()
            await cards.first().tap()
          }
          const confirm = page.getByTestId('confirm-action-confirm')
          await expect(confirm).toBeInViewport()
          await confirm.tap()
          passes++
        }
        await expect.poll(async () => Number((await read()).revision)).toBeGreaterThan(Number(current.revision))
        await expect(page.getByTestId('action-error-message')).toHaveCount(0)
      }
      expect(passes).toBe(6)
      expect(undidPass).toBe(true)
      await expect(page.getByTestId('final-scoring-modal')).toBeVisible()
      await expect(page.getByTestId('game-decision-strip')).toContainText('Game over')
      await expect(page.getByTestId('player-summary-bar')).not.toContainText('TURN')
      await expectPhoneWidth(page)
      await page.getByTestId('final-scoring-modal-close').tap()
      await page.getByRole('button', { name: /Game log/ }).tap()
      await expect(page.getByTestId('solo-history-content').locator('li[data-opponent="true"]').filter({ hasText: 'Passed' })).toHaveCount(6)
      await page.getByRole('button', { name: 'Close Game log' }).tap()
    }
    const back = page.getByRole('link', { name: 'Back to lobby' })
    if (touch) await back.tap()
    else await back.click()
    await expect(section).toBeVisible()
  } finally {
    observer.close()
  }
}

test.describe('Auction Setup UI Click-Driven (Real Server)', () => {
  test.setTimeout(360_000)

  test('@smoke auction setup goes from lobby to action phase through UI decisions', async ({ browser, page }) => {
    await runAuctionToActionPhase(browser, page, 'auction')
  })

  test('@smoke fast auction setup goes from lobby to action phase through UI decisions', async ({ browser, page }) => {
    await runAuctionToActionPhase(browser, page, 'fast_auction')
  })
})

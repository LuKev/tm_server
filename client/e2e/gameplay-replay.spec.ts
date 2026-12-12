import { expect, test } from '@playwright/test'
import { makeBaseGameState } from './support/gameStateFactory'
import { installMockWebSocket } from './support/mockWebSocket'

for (const width of [1280, 1920]) {
  test(`replay keeps its existing panels and read-only controls at ${width}px`, async ({ page }, testInfo) => {
    await page.setViewportSize({ width, height: width === 1280 ? 720 : 1080 })
    await installMockWebSocket(page)
    const state = makeBaseGameState()
    const errors: string[] = []
    page.on('pageerror', error => errors.push(error.message))
      page.on('console', message => { if (message.type() === 'error') errors.push(message.text()) })
    await page.route('**/api/replay/start', route => route.fulfill({ json: {
      currentIndex: 0, totalActions: 2, logStrings: ['p1 builds a dwelling', 'p2 passes'], logLocations: [], players: state.turnOrder,
    } }))
    await page.route('**/api/replay/state?*', route => route.fulfill({ json: state }))
    await page.route('**/api/replay/next', route => route.fulfill({ json: { ...state, currentTurn: 1 } }))
    await page.goto('/replay/test-game')
    await expect(page.getByTestId('hex-grid-canvas')).toBeVisible()
    await expect(page.locator('[data-panel]')).toHaveCount(9)
    await expect(page.getByTestId('power-action-4')).toBeDisabled()
    await page.getByRole('group', { name: 'Replay controls' }).getByRole('button', { name: 'Next', exact: true }).click()
    await expect(page.getByText('Action: 1 / 2')).toBeVisible()
    await page.getByRole('button', { name: 'Lock Layout', exact: true }).click()
    await expect(page.locator('.layout')).toHaveClass(/layout-locked/)
    await page.screenshot({ path: testInfo.outputPath(`replay-${width}.png`), fullPage: true, animations: 'disabled' })
    await page.getByRole('button', { name: 'Unlock Layout', exact: true }).click()
    await page.getByRole('button', { name: 'Reset Layout', exact: true }).click()
    expect(errors).toEqual([])
    expect(await page.evaluate(() => window.__tmE2E?.performActions())).toEqual([])
  })
}

test('a pending replay step excludes a second cursor mutation and live snapshots', async ({ page }) => {
  await installMockWebSocket(page)
  const state = makeBaseGameState()
  await page.route('**/api/replay/start', route => route.fulfill({ json: {
    currentIndex: 0, totalActions: 2, logStrings: ['one', 'two'], logLocations: [], players: state.turnOrder,
  } }))
  await page.route('**/api/replay/state?*', route => route.fulfill({ json: state }))
  let release!: () => void
  const blocked = new Promise<void>(resolve => { release = resolve })
  let steps = 0
  await page.route('**/api/replay/next', async route => {
    steps++
    await blocked
    await route.fulfill({ json: state })
  })
  await page.goto('/replay/test-game')
  const controls = page.getByRole('group', { name: 'Replay controls' })
  const next = controls.getByRole('button', { name: 'Next', exact: true })
  await next.click()
  await expect.poll(() => steps).toBe(1)
  await expect(next).toBeDisabled()
  await expect(controls.getByRole('button', { name: 'Restart' })).toBeDisabled()
  await next.evaluate(element => (element as HTMLButtonElement).click())
  const board = page.getByTestId('hex-grid-canvas')
  await expect(board).toBeVisible()
  const before = await board.evaluate(canvas => (canvas as HTMLCanvasElement).toDataURL())
  await page.evaluate(snapshot => window.__tmE2E?.emit({ type: 'game_state_update', payload: snapshot }),
    { ...state, map: { ...state.map, hexes: {} } })
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))
  expect(await board.evaluate(canvas => (canvas as HTMLCanvasElement).toDataURL())).toBe(before)
  release()
  await expect(controls.getByText('Action: 1 / 2')).toBeVisible()
  expect(steps).toBe(1)
})

test('import locks both forms until the successful redirect', async ({ page }) => {
  await installMockWebSocket(page)
  const state = makeBaseGameState()
  await page.route('**/api/replay/start', route => route.fulfill({ json: {
    currentIndex: 0, totalActions: 0, logStrings: [], logLocations: [], players: state.turnOrder,
  } }))
  await page.route('**/api/replay/state?*', route => route.fulfill({ json: state }))
  await page.goto('/import')
  await page.getByPlaceholder('https://boardgamearena.com/table?table=754319350').fill('https://boardgamearena.com/table?table=42')
  await page.getByRole('button', { name: 'Import Game', exact: true }).click()
  await expect(page.getByText('Game loaded! Redirecting...')).toBeVisible()
  await expect(page.getByPlaceholder('my-snellman-game-2026')).toBeDisabled()
  await expect(page).toHaveURL(/\/replay\/42$/)
})

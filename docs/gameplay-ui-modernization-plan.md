# Gameplay UI maintenance

Preserve the recognizable panel placement and drag, resize, lock and reset
controls. Keep shared game/replay tile faces, scoped gameplay theme, named
native controls, keyboard fallback, and dialog focus containment. Client
builds must work from `client/` without repo-root styling configuration.

Run the [production build and browser checks](../client/README.md). For board
changes, review all four 2-/4-player, 1280/1920 Chromium baselines. For action
changes, exercise real clicks, a rejected action and correction, keyboard
choices, and any affected full-game traces. The browser and server checks cover
Snellman S69, S60 and S61 final VP. Historical implementation and evidence
locations: `git show b689fbd:docs/gameplay-ui-modernization-plan.md`.

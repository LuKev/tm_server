// Game state store using Zustand
import { create } from 'zustand';
import { immer } from 'zustand/middleware/immer';
import type { GameState, PlayerState } from '../types/game.types';

interface GameStore {
  // State
  gameState: GameState | null;
  replayOwner: symbol | null;
  localPlayerId: string | null;
  playerIdsByGame: Record<string, string>;

  // Computed getters
  getCurrentPlayer: () => PlayerState | null;
  isMyTurn: () => boolean;

  // Actions
  setGameState: (state: GameState, owner?: symbol) => void;
  enterReplay: (owner: symbol) => () => void;
  setLocalPlayerId: (id: string) => void;
  bindLocalPlayerToGame: (gameId: string, playerId: string) => void;
  updateGameState: (updater: (draft: GameState) => void) => void;
  reset: () => void;
}

import { persist } from 'zustand/middleware';

export const useGameStore = create<GameStore>()(
  persist(
    immer((set, get) => ({
      // Initial state
      gameState: null,
      replayOwner: null,
      localPlayerId: null,
      playerIdsByGame: {},

      // Computed getters
      getCurrentPlayer: () => {
        const { gameState, localPlayerId } = get();
        if (!gameState || !localPlayerId) return null;
        return (gameState.players[localPlayerId] as PlayerState | undefined) ?? null;
      },

      isMyTurn: () => {
        const { gameState, localPlayerId } = get();
        if (!gameState || !localPlayerId) return false;
        const currentPlayerId = gameState.turnOrder[gameState.currentTurn];
        return currentPlayerId === localPlayerId;
      },

      // Actions
      // Only the mounted replay may publish its snapshots. Live sockets use null.
      enterReplay: (owner) => {
        set({ replayOwner: owner, gameState: null });
        return () => {
          if (get().replayOwner === owner) set({ replayOwner: null, gameState: null });
        };
      },

      setGameState: (gameState, owner) => {
        if (get().replayOwner === (owner ?? null)) set({ gameState });
      },

      setLocalPlayerId: (localPlayerId) => {
        set({ localPlayerId });
      },

      bindLocalPlayerToGame: (gameId, playerId) => {
        set((state) => {
          state.localPlayerId = playerId;
          state.playerIdsByGame[gameId] = playerId;
        });
      },

      updateGameState: (updater) => {
        set((state) => {
          if (state.gameState && state.replayOwner === null) {
            updater(state.gameState);
          }
        });
      },

      reset: () => {
        set({ gameState: null, localPlayerId: null, playerIdsByGame: {} });
      },
    })),
    {
      name: 'tm-game-storage', // unique name
      partialize: (state) => ({ localPlayerId: state.localPlayerId, playerIdsByGame: state.playerIdsByGame }),
    }
  )
);

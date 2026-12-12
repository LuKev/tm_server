import React from 'react';

interface ReplayControlsProps {
    busy: boolean;
    onStart: (restart?: boolean) => void;
    onNext: () => void;
    onPrev: () => void;
    onToggleAutoPlay: () => void;
    isAutoPlaying: boolean;
    currentIndex: number;
    totalActions: number;
    gameId: string;
}

export const ReplayControls: React.FC<ReplayControlsProps> = ({
    busy,
    onStart,
    onNext,
    onPrev,
    onToggleAutoPlay,
    isAutoPlaying,
    currentIndex,
    totalActions,
    gameId,
}) => {
    return (
        <div role="group" aria-label="Replay controls" className="flex items-center gap-4 bg-white p-4 rounded-lg shadow-md mb-4">
            <div className="text-lg font-bold text-gray-700">
                Replay: {gameId}
            </div>

            <div className="flex-1" />

            <div className="text-sm text-gray-600 font-mono">
                Action: {currentIndex} / {totalActions}
            </div>

            <div className="flex gap-2">
                <button
                    disabled={busy}
                    onClick={() => { onStart(true); }}
                    className="px-4 py-2 bg-green-600 hover:bg-green-700 text-white rounded font-medium transition-colors"
                >
                    Restart
                </button>

                <button
                    onClick={onPrev}
                    disabled={busy || isAutoPlaying || currentIndex <= 0}
                    className="px-4 py-2 bg-blue-600 hover:bg-blue-700 text-white rounded font-medium transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
                >
                    Back
                </button>

                <button
                    onClick={onNext}
                    disabled={busy || isAutoPlaying || currentIndex >= totalActions}
                    className="px-4 py-2 bg-blue-600 hover:bg-blue-700 text-white rounded font-medium transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
                >
                    Next
                </button>

                <button
                    onClick={onToggleAutoPlay}
                    disabled={(!isAutoPlaying && busy) || currentIndex >= totalActions}
                    className={`px-4 py-2 rounded font-medium transition-colors text-white ${isAutoPlaying
                        ? 'bg-red-500 hover:bg-red-600'
                        : 'bg-purple-600 hover:bg-purple-700'
                        } disabled:opacity-50 disabled:cursor-not-allowed`}
                >
                    {isAutoPlaying ? 'Pause' : 'Auto-Play'}
                </button>

                <button
                    onClick={() => { window.open(`/api/replay/snapshot?gameId=${encodeURIComponent(gameId)}`, '_blank'); }}
                    className="px-4 py-2 bg-gray-600 hover:bg-gray-700 text-white rounded font-medium transition-colors"
                >
                    Export Snapshot
                </button>
            </div>
        </div>
    );
};

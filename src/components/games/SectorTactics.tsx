import { useState } from 'react';
import { playSound } from '../../audio';
import { isTutorialSeen, Metric, TutorialOverlay, type GameTutorial } from './GameTutorial';
import { recordScore } from './scores';
import { useGameKeys } from './useGameKeys';

interface SectorTacticsProps {
  /** The game's tab is on screen, so it gets the keyboard. */
  active: boolean;
}

const TUTORIAL: GameTutorial = {
  name: 'SECTOR TACTICS',
  objective: 'Move your crew units to capture the enemy CORE (X) before drones eliminate your COMMAND (C).',
  controls: [
    { key: 'CLICK UNIT', action: 'Select a crew unit (C, S, or L)' },
    { key: 'CLICK CELL', action: 'Move selected unit to a highlighted legal cell' },
    { key: 'C = COMMAND', action: 'Moves 1 step in any direction (including diagonal)' },
    { key: 'S = SCOUT', action: 'Moves 1 step orthogonally (up/down/left/right)' },
    { key: 'L = LANCE', action: 'Moves up to 2 steps orthogonally' },
  ],
};

type TacticalSide = 'crew' | 'system';
type TacticalUnitRole = 'command' | 'scout' | 'lance' | 'core' | 'drone';

interface TacticalUnit {
  id: string;
  side: TacticalSide;
  role: TacticalUnitRole;
  label: string;
  row: number;
  col: number;
}

const TACTICS_SIZE = 6;

function createTacticsUnits(): TacticalUnit[] {
  return [
    { id: 'cmd', side: 'crew', role: 'command', label: 'C', row: 5, col: 2 },
    { id: 'scout-a', side: 'crew', role: 'scout', label: 'S', row: 5, col: 0 },
    { id: 'scout-b', side: 'crew', role: 'scout', label: 'S', row: 5, col: 5 },
    { id: 'lance-a', side: 'crew', role: 'lance', label: 'L', row: 4, col: 1 },
    { id: 'lance-b', side: 'crew', role: 'lance', label: 'L', row: 4, col: 4 },
    { id: 'core', side: 'system', role: 'core', label: 'X', row: 0, col: 2 },
    { id: 'drone-a', side: 'system', role: 'drone', label: 'D', row: 0, col: 0 },
    { id: 'drone-b', side: 'system', role: 'drone', label: 'D', row: 0, col: 5 },
    { id: 'drone-c', side: 'system', role: 'drone', label: 'D', row: 1, col: 2 },
    { id: 'drone-d', side: 'system', role: 'drone', label: 'D', row: 1, col: 3 },
  ];
}

function isInsideTactics(row: number, col: number) {
  return row >= 0 && row < TACTICS_SIZE && col >= 0 && col < TACTICS_SIZE;
}

function tacticalDistance(a: { row: number; col: number }, b: { row: number; col: number }) {
  return Math.abs(a.row - b.row) + Math.abs(a.col - b.col);
}

function getTacticalUnitAt(units: TacticalUnit[], row: number, col: number) {
  return units.find((unit) => unit.row === row && unit.col === col);
}

function getLegalTacticalMoves(unit: TacticalUnit, units: TacticalUnit[]) {
  const moves: Array<{ row: number; col: number }> = [];
  const addMove = (row: number, col: number) => {
    if (!isInsideTactics(row, col)) return false;
    const occupant = getTacticalUnitAt(units, row, col);
    if (occupant?.side === unit.side) return false;
    moves.push({ row, col });
    return !occupant;
  };

  if (unit.role === 'command') {
    for (let rowOffset = -1; rowOffset <= 1; rowOffset += 1) {
      for (let colOffset = -1; colOffset <= 1; colOffset += 1) {
        if (rowOffset !== 0 || colOffset !== 0) addMove(unit.row + rowOffset, unit.col + colOffset);
      }
    }
  }

  if (unit.role === 'scout') {
    [[-1, 0], [1, 0], [0, -1], [0, 1]].forEach(([rowOffset, colOffset]) => addMove(unit.row + rowOffset, unit.col + colOffset));
  }

  if (unit.role === 'lance') {
    [[-1, 0], [1, 0], [0, -1], [0, 1]].forEach(([rowOffset, colOffset]) => {
      for (let step = 1; step <= 2; step += 1) {
        if (!addMove(unit.row + rowOffset * step, unit.col + colOffset * step)) break;
      }
    });
  }

  return moves;
}

function isLegalTacticalMove(moves: Array<{ row: number; col: number }>, row: number, col: number) {
  return moves.some((move) => move.row === row && move.col === col);
}

function advanceSystemTurn(units: TacticalUnit[]) {
  const crew = units.filter((unit) => unit.side === 'crew');
  const drones = units.filter((unit) => unit.role === 'drone');

  for (const drone of drones) {
    const target = crew
      .slice()
      .sort((a, b) => tacticalDistance(drone, a) - tacticalDistance(drone, b))[0];
    if (!target) break;

    const candidates = [
      { row: drone.row + Math.sign(target.row - drone.row), col: drone.col },
      { row: drone.row, col: drone.col + Math.sign(target.col - drone.col) },
      { row: drone.row - 1, col: drone.col },
      { row: drone.row + 1, col: drone.col },
      { row: drone.row, col: drone.col - 1 },
      { row: drone.row, col: drone.col + 1 },
    ]
      .filter((move) => isInsideTactics(move.row, move.col))
      .sort((a, b) => tacticalDistance(a, target) - tacticalDistance(b, target));

    for (const move of candidates) {
      const occupant = getTacticalUnitAt(units, move.row, move.col);
      if (occupant?.side === 'system') continue;

      const nextUnits = units
        .filter((unit) => !(unit.side === 'crew' && unit.row === move.row && unit.col === move.col))
        .map((unit) => (unit.id === drone.id ? { ...unit, row: move.row, col: move.col } : unit));
      const commandAlive = nextUnits.some((unit) => unit.role === 'command');

      return {
        units: nextUnits,
        over: !commandAlive,
        status: occupant ? `DRONE TOOK ${occupant.label}` : 'SYSTEM ADVANCED',
      };
    }
  }

  return { units, over: false, status: 'SYSTEM WAIT' };
}

export default function SectorTactics({ active }: SectorTacticsProps) {
  const [showTutorial, setShowTutorial] = useState(() => !isTutorialSeen(TUTORIAL));
  const [units, setUnits] = useState<TacticalUnit[]>(() => createTacticsUnits());
  const [selectedId, setSelectedId] = useState('cmd');
  const [status, setStatus] = useState('CAPTURE X CORE');
  const [moves, setMoves] = useState(0);
  const [over, setOver] = useState(false);
  const selected = units.find((unit) => unit.id === selectedId && unit.side === 'crew') ?? units.find((unit) => unit.side === 'crew');
  const legalMoves = selected ? getLegalTacticalMoves(selected, units) : [];
  const crewCount = units.filter((unit) => unit.side === 'crew').length;
  const systemCount = units.filter((unit) => unit.side === 'system').length;

  const reset = () => {
    setUnits(createTacticsUnits());
    setSelectedId('cmd');
    setStatus('CAPTURE X CORE');
    setMoves(0);
    setOver(false);
    playSound('granted', 0.1);
  };

  const handleCell = (row: number, col: number) => {
    if (over) {
      reset();
      return;
    }

    const occupant = getTacticalUnitAt(units, row, col);
    if (occupant?.side === 'crew') {
      setSelectedId(occupant.id);
      setStatus(`${occupant.label} READY`);
      playSound('folder', 0.06);
      return;
    }

    if (!selected || !isLegalTacticalMove(legalMoves, row, col)) {
      setStatus('NO ROUTE');
      playSound('denied', 0.07);
      return;
    }

    const capturedCore = occupant?.role === 'core';
    const nextMoves = moves + 1;
    const afterCrewMove = units
      .filter((unit) => !(unit.side === 'system' && unit.row === row && unit.col === col))
      .map((unit) => (unit.id === selected.id ? { ...unit, row, col } : unit));
    setMoves(nextMoves);

    if (capturedCore) {
      setUnits(afterCrewMove);
      setStatus('CORE CAPTURED');
      setOver(true);
      const survivors = afterCrewMove.filter((unit) => unit.side === 'crew').length;
      const score = Math.max(100, 700 - nextMoves * 25 + survivors * 35);
      recordScore('tactics', { score, moves: nextMoves, newGame: true });
      playSound('game', 0.14);
      return;
    }

    const systemTurn = advanceSystemTurn(afterCrewMove);
    setUnits(systemTurn.units);
    setStatus(systemTurn.over ? 'COMMAND LOST' : systemTurn.status);
    setOver(systemTurn.over);
    if (systemTurn.over) recordScore('tactics', { score: 0, newGame: true });
    playSound(systemTurn.over ? 'error' : 'scan', 0.08);
  };

  useGameKeys(active && !showTutorial, { r: reset });

  return (
    <div className={`relative flex flex-col items-center justify-center w-full h-full p-[3vh]`}>
      {showTutorial && <TutorialOverlay tutorial={TUTORIAL} onDismiss={() => setShowTutorial(false)} />}

      <div className="text-[1.6vh] tracking-[0.3em] font-display mb-[2vh] text-muthur-primary opacity-80">
        SECTOR TACTICS
      </div>

      <div className={`grid grid-cols-[1fr_0.5fr] gap-[3vh] max-w-[80vh] w-full flex-1 min-h-0`}>
        <div className={`grid grid-cols-6 grid-rows-6 gap-[0.5vh] min-h-0 max-h-[55vh]`}>
          {Array.from({ length: TACTICS_SIZE * TACTICS_SIZE }, (_, index) => {
            const row = Math.floor(index / TACTICS_SIZE);
            const col = index % TACTICS_SIZE;
            const unit = getTacticalUnitAt(units, row, col);
            const legal = isLegalTacticalMove(legalMoves, row, col);
            const selectedCell = unit?.id === selected?.id;
            return (
              <button
                key={`${row}-${col}`}
                onClick={() => handleCell(row, col)}
                className={`min-h-0 border text-[max(10.5px,1.3vh)] font-display tracking-wider transition-all ${
                  selectedCell
                    ? 'border-muthur-primary bg-muthur-primary text-muthur-bg'
                    : unit?.side === 'system'
                    ? 'border-muthur-accent text-muthur-accent bg-[rgba(255,59,83,0.12)]'
                    : unit?.side === 'crew'
                    ? 'border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.36)] text-muthur-primary bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.08)]'
                    : legal
                    ? 'border-muthur-primary bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.12)]'
                    : 'border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.11)] bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.025)]'
                }`}
              >
                {unit?.label ?? (legal ? '+' : '')}
              </button>
            );
          })}
        </div>
        <div className="border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.12)] p-[1.2vh] min-w-0 flex flex-col justify-between">
          <div className="grid grid-cols-2 gap-[0.6vh]">
            <Metric label="STATE" value={status} />
            <Metric label="MOVES" value={String(moves)} />
            <Metric label="CREW" value={String(crewCount)} />
            <Metric label="SYSTEM" value={String(systemCount)} />
          </div>
          <div className="text-[max(10.5px,0.9vh)] text-muthur-secondary opacity-55 leading-relaxed my-[1vh]">
            Click a unit, then a marked cell. Capture X before drones pin C.
          </div>
          <button onClick={reset} className="h-[4vh] border border-muthur-primary text-muthur-primary tracking-widest text-[max(10.5px,1.1vh)]">
            RESET [R]
          </button>
          <button
            onClick={() => setShowTutorial(true)}
            className="mt-[0.8vh] h-[3vh] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] text-muthur-secondary tracking-widest text-[max(10.5px,0.9vh)] hover:border-muthur-primary transition-colors"
          >
            HELP
          </button>
        </div>
      </div>
    </div>
  );
}

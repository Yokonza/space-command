// Plays white for hands/tests/chess.rs: a position comes in, "from to" goes out, "end" when the game is over.
// It also proves the clicks: each new position must follow from its own last move and one legal reply.
import { readFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import vm from 'node:vm';

const html = readFileSync(new URL('./index.html', import.meta.url), 'utf8');
const source = html.match(/<script id="chess-engine">([\s\S]*?)<\/script>/)[1];
const context = vm.createContext({});
vm.runInContext(`${source}\nglobalThis.Chess = Chess; globalThis.bestMove = bestMove; globalThis.applyMove = typeof applyMove === 'function' ? applyMove : null;`, context);
const { Chess, bestMove } = context;

const after = (fen, move) => { const g = new Chess(fen); g.move(move); return g.fen(); };
let mine = null;
for await (const fen of createInterface({ input: process.stdin })) {
  if (mine && fen !== mine && !new Chess(mine).moves().some(m => after(mine, m) === fen)) {
    console.log(`wrong ${mine}`);
    break;
  }
  const game = new Chess(fen);
  const move = game.turn === 'w' && game.moves().length ? bestMove(game, 2) : null;
  if (!move) { console.log('end'); break; }
  mine = after(fen, move);
  console.log(`${move.from} ${move.to}`);
}

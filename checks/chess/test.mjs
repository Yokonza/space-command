import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const html = readFileSync(new URL('./index.html', import.meta.url), 'utf8');
const source = html.match(/<script id="chess-engine">([\s\S]*?)<\/script>/)?.[1];
assert.ok(source, 'index.html contains the chess engine');
const context = vm.createContext({});
vm.runInContext(`${source}\nglobalThis.Chess = Chess;`, context);
const { Chess } = context;

const cases = [
  ['start position', 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1', [[3, 8902], [4, 197281]]],
  ['Kiwipete', 'r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1', [[2, 2039]]],
];

for (const [name, fen, depths] of cases) {
  const game = new Chess(fen);
  for (const [depth, expected] of depths) {
    const actual = game.perft(depth);
    assert.equal(actual, expected, `${name}, depth ${depth}`);
    console.log(`${name}, depth ${depth}: ${actual}`);
  }
}

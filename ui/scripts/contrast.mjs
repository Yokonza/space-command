// Measures every visible text against what is really drawn behind it, at several places of the clouds.
// Needs `npx vite` running. Usage: node scripts/contrast.mjs [scenes] [--theme=light,purple,dark] [--glass=off] [--strength=1]
// Behind a text counts its worst tenth: light pixels for light words, dark ones for dark words.
process.argv.push("--measure");
await import("./horizon.mjs");

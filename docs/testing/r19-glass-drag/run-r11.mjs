// Execute the existing R11 driver unchanged. Node can retain a WebSocket
// close handle after the isolated Chrome is already gone.
await import('../r11-render-performance/replay.mjs');
process.exit(0);

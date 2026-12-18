export type { Session as Connection, Link } from '../../pkg/clipleaf_phone.js';

export async function loadRelay() {
  const wasm = await import('../../pkg/clipleaf_phone.js');
  await wasm.default();
  return wasm.connect;
}

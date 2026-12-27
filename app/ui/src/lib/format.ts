export const db = (v: number) => (v <= -60 ? 'Off' : `${v > 0 ? '+' : ''}${+v.toFixed(1)} dB`);
export const signed = (v: number, digits = 0) => `${v > 0 ? '+' : ''}${+v.toFixed(digits)}`;
export const seconds = (s: number) => (s < 1 ? `${Math.round(s * 1000)} ms` : `${s.toFixed(2)} s`);
export const hz = (v: number) => (v >= 1000 ? `${+(v / 1000).toFixed(1)} kHz` : `${Math.round(v)} Hz`);
export const clock = (s: number) => `${Math.floor(s / 60)}:${(s % 60).toFixed(2).padStart(5, '0')}`;
export const plural = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString()} ${n === 1 ? one : many}`;
export const megabytes = (bytes: number) => `${(bytes / 1048576).toFixed(1)} MB`;
export const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
export const stem = (path: string) => fileName(path).replace(/\.[^.]+$/, '');

export function ago(ms: number): string {
  const minutes = Math.round((Date.now() - ms) / 60000);
  if (minutes < 1) return 'just now';
  if (minutes < 60) return `${minutes} min ago`;
  if (minutes < 60 * 24) return `${Math.round(minutes / 60)} h ago`;
  return new Date(ms).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
}

/** `A`, `A and B`, `A, B and C`, `A, B and 4 more`. */
export function list(names: string[], most = 4): string {
  if (names.length <= 1) return names[0] ?? '';
  const shown = names.length > most ? names.slice(0, most - 1) : names.slice(0, -1);
  const rest = names.length - shown.length;
  return `${shown.join(', ')} and ${rest > 1 ? `${rest} more` : names.at(-1)}`;
}

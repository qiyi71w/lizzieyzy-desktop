/** A remaining or estimated time as a clock reads it, whole seconds rounded up: mm:ss, or h:mm:ss
 *  from an hour on (整盘精析's 预计剩余约, a download's remaining time). */
export function clockDuration(ms: number): string {
  const seconds = Math.max(0, Math.ceil(ms / 1000));
  const pad = (n: number) => String(n).padStart(2, "0");
  const hours = Math.floor(seconds / 3600);
  return hours > 0 ? `${hours}:${pad(Math.floor(seconds / 60) % 60)}:${pad(seconds % 60)}` : `${pad(Math.floor(seconds / 60))}:${pad(seconds % 60)}`;
}

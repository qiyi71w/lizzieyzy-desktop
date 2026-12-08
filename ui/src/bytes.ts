/** A file size for people (WindowsUpdateDialog.formatBytes): bytes, then KB, MB or GB with one
 *  decimal. */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  let value = bytes;
  const units = ["KB", "MB", "GB"];
  let unit = -1;
  do {
    value /= 1024;
    unit++;
  } while (value >= 1024 && unit < units.length - 1);
  return `${value.toFixed(1)} ${units[unit]}`;
}

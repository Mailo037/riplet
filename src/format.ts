const ago = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });
export function formatAgo(date: string) {
  const minutes = (Date.parse(date) - Date.now()) / 60_000;
  if (!(minutes < -1)) return 'now';
  if (minutes > -60) return ago.format(Math.round(minutes), 'minute');
  if (minutes > -1440) return ago.format(Math.round(minutes / 60), 'hour');
  if (minutes > -43_200) return ago.format(Math.round(minutes / 1440), 'day');
  return new Date(date).toLocaleDateString('en', { day: 'numeric', month: 'short', year: 'numeric' });
}

export function formatBytes(bytes: number) {
  if (!Number.isFinite(bytes) || bytes < 0) return 'Unknown size';
  if (bytes < 1000) return `${Math.round(bytes)} B`;
  const unit = Math.min(Math.floor(Math.log10(bytes) / 3), 3);
  return `${(bytes / 1000 ** unit).toFixed(unit === 3 ? 2 : 0)} ${['B', 'KB', 'MB', 'GB'][unit]}`;
}

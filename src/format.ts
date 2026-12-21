export function formatBytes(bytes: number) {
  if (!Number.isFinite(bytes) || bytes < 0) return 'Unknown size';
  if (bytes < 1000) return `${Math.round(bytes)} B`;
  const unit = Math.min(Math.floor(Math.log10(bytes) / 3), 3);
  return `${(bytes / 1000 ** unit).toFixed(unit === 3 ? 2 : 0)} ${['B', 'KB', 'MB', 'GB'][unit]}`;
}

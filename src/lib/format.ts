// Format angka dan waktu untuk teks UI, mengikuti bahasa UI yang aktif.

const dayMs = 24 * 60 * 60 * 1000;

function startOfDay(timestamp: number): number {
  const date = new Date(timestamp);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

/** Waktu relatif berbasis hari kalender: "today", "yesterday", "3 days ago", "last week". */
export function formatRelativeDay(timestamp: number, now: number, language: string): string {
  const days = Math.round((startOfDay(now) - startOfDay(timestamp)) / dayMs);
  const formatter = new Intl.RelativeTimeFormat(language, { numeric: "auto" });
  if (days < 7) return formatter.format(-Math.max(days, 0), "day");
  if (days < 30) return formatter.format(-Math.floor(days / 7), "week");
  if (days < 365) return formatter.format(-Math.floor(days / 30), "month");
  return formatter.format(-Math.floor(days / 365), "year");
}

/** Ukuran berkas dalam satuan desimal (1 GB = 10^9 byte), satu angka di belakang koma. */
export function formatBytes(bytes: number, language: string): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  const digits = unit === 0 ? 0 : 1;
  const number = new Intl.NumberFormat(language, { maximumFractionDigits: digits }).format(value);
  return `${number} ${units[unit]}`;
}

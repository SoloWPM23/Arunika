// Format angka dan waktu untuk teks UI sesuai bahasa aktif.
// Satu hari dalam milidetik.
const dayMs = 24 * 60 * 60 * 1000;

// Mengembalikan awal hari dari timestamp.
function startOfDay(timestamp: number): number {
  const date = new Date(timestamp);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

// Memformat waktu relatif berdasarkan hari kalender.
export function formatRelativeDay(timestamp: number, now: number, language: string): string {
  const days = Math.round((startOfDay(now) - startOfDay(timestamp)) / dayMs);
  const formatter = new Intl.RelativeTimeFormat(language, { numeric: "auto" });
  if (days < 7) return formatter.format(-Math.max(days, 0), "day");
  if (days < 30) return formatter.format(-Math.floor(days / 7), "week");
  if (days < 365) return formatter.format(-Math.floor(days / 30), "month");
  return formatter.format(-Math.floor(days / 365), "year");
}

// Memformat ukuran file dalam satuan desimal dengan satu angka di belakang koma.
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

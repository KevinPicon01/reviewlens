/** Iniciales y tono de un avatar generado a partir del login (sin pedir imagenes a la red). */
export function avatar(login: string): { initials: string; hue: number } {
  const parts = login
    .replace(/\[bot\]$/i, " bot")
    .split(/[-_.\s]+/)
    .map((p) => p.replace(/[^a-z]/gi, ""))
    .filter(Boolean);
  const initials =
    parts.length >= 2 ? parts[0][0] + parts[1][0] : parts.length === 1 ? parts[0].slice(0, 2) : "?";
  let hash = 0;
  for (const ch of login) hash = (hash * 31 + ch.charCodeAt(0)) >>> 0;
  return { initials: initials.toUpperCase(), hue: hash % 360 };
}

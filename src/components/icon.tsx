// Ikon dari Arunika.figcraft (halaman Assets, frame Icons), diekspor ke src/assets/icons.
import styles from "./icon.module.css";

const svgByFile = import.meta.glob("../assets/icons/*.svg", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

export const iconSvgs: Record<string, string> = Object.fromEntries(
  Object.entries(svgByFile).map(([path, svg]) => [path.split("/").pop()!.replace(".svg", ""), svg]),
);

type iconProps = { name: string; size?: number };

export function Icon({ name, size = 18 }: iconProps) {
  const svg = iconSvgs[name];
  if (!svg) throw new Error(`Unknown icon: ${name}`);
  return (
    <span
      className={styles.icon}
      style={{ width: size, height: size }}
      aria-hidden="true"
      // SVG berasal dari aset aplikasi sendiri, bukan dari konten sumber pengguna.
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}

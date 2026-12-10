// Komponen ikon dari kumpulan SVG di src/assets/icons.
import styles from "./icon.module.css";

// Isi SVG mentah per file ikon.
const svgByFile = import.meta.glob("../assets/icons/*.svg", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

// Isi SVG per nama ikon.
export const iconSvgs: Record<string, string> = Object.fromEntries(
  Object.entries(svgByFile).map(([path, svg]) => [path.split("/").pop()!.replace(".svg", ""), svg]),
);

type iconProps = { name: string; size?: number };

// Menampilkan ikon SVG berdasarkan nama.
export function Icon({ name, size = 18 }: iconProps) {
  const svg = iconSvgs[name];
  if (!svg) throw new Error(`Unknown icon: ${name}`);
  return (
    <span
      className={styles.icon}
      style={{ width: size, height: size }}
      aria-hidden="true"
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}

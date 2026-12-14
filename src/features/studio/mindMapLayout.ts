// Tata letak pohon Mind Map mendatar: kolom per level, tinggi per cabang yang terbuka, dan garis penghubung.

// Node Mind Map dari isi output.
export type mindMapNode = { label: string; children: mindMapNode[] };

// Node yang sudah diberi posisi; x dan y adalah tepi kiri dan titik tengah vertikal.
export type placedNode = {
  id: string;
  parentId: string | null;
  label: string;
  depth: number;
  x: number;
  y: number;
  width: number;
  height: number;
  hasChildren: boolean;
  expanded: boolean;
};

// Ukuran node, jarak, dan batas lebar label.
export const sizes = { rootHeight: 48, nodeHeight: 40, gapX: 64, gapY: 16, padX: 16, chevron: 24, minWidth: 120, maxWidth: 280 };

// Menyusun node yang terlihat dalam urutan baca beserta posisinya.
export function layoutTree(root: mindMapNode, expanded: ReadonlySet<string>, measure: (label: string, depth: number) => number): placedNode[] {
  // Lebar alami node dari lebar teks, ruang chevron, dan batasnya.
  const naturalWidth = (node: mindMapNode, depth: number) =>
    Math.min(sizes.maxWidth, Math.max(sizes.minWidth, measure(node.label, depth) + sizes.padX * 2 + (node.children.length && depth > 0 ? sizes.chevron : 0)));
  const subtopics = root.children.flatMap((child) => child.children);
  const columnWidth = [
    naturalWidth(root, 0),
    Math.max(0, ...root.children.map((child) => naturalWidth(child, 1))),
    Math.max(0, ...subtopics.map((child) => naturalWidth(child, 2))),
  ];
  const columnX = [0, columnWidth[0] + sizes.gapX, columnWidth[0] + columnWidth[1] + sizes.gapX * 2];
  const placed: placedNode[] = [];
  let cursor = 0;

  // Menempatkan node dan anaknya yang terbuka, lalu mengembalikan titik tengah vertikalnya.
  const place = (node: mindMapNode, id: string, parentId: string | null, depth: number): number => {
    const height = depth === 0 ? sizes.rootHeight : sizes.nodeHeight;
    const isOpen = expanded.has(id) && node.children.length > 0;
    const entry: placedNode = {
      id,
      parentId,
      label: node.label,
      depth,
      x: columnX[depth],
      y: 0,
      width: columnWidth[depth],
      height,
      hasChildren: node.children.length > 0,
      expanded: isOpen,
    };
    placed.push(entry);
    if (isOpen) {
      const centers = node.children.map((child, index) => place(child, `${id}.${index}`, id, depth + 1));
      entry.y = (centers[0] + centers[centers.length - 1]) / 2;
    } else {
      entry.y = cursor + height / 2;
      cursor += height + sizes.gapY;
    }
    return entry.y;
  };
  place(root, "0", null, 0);
  return placed;
}

// Menyusun path kurva dari sisi kanan induk ke sisi kiri anak.
export function linkPath(parent: placedNode, child: placedNode): string {
  const startX = parent.x + parent.width;
  const middle = (startX + child.x) / 2;
  return `M ${startX} ${parent.y} C ${middle} ${parent.y}, ${middle} ${child.y}, ${child.x} ${child.y}`;
}

// Batas pohon yang terlihat.
export function boundsOf(nodes: placedNode[]) {
  const left = Math.min(...nodes.map((node) => node.x));
  const top = Math.min(...nodes.map((node) => node.y - node.height / 2));
  const right = Math.max(...nodes.map((node) => node.x + node.width));
  const bottom = Math.max(...nodes.map((node) => node.y + node.height / 2));
  return { left, top, width: right - left, height: bottom - top };
}

// Memotong label dengan elipsis agar muat di lebar tertentu.
export function fitLabel(label: string, maxWidth: number, measure: (text: string) => number): string {
  if (measure(label) <= maxWidth) return label;
  let end = label.length;
  while (end > 1 && measure(`${label.slice(0, end).trimEnd()}...`) > maxWidth) end -= 1;
  return `${label.slice(0, end).trimEnd()}...`;
}

// Viewer Mind Map di panel tengah: pohon SVG yang bisa dibuka tutup, keyboard, zoom, geser, tanya di chat, dan export PNG.
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { useTranslation } from "react-i18next";
import { Button, IconButton } from "../../components/button";
import { tauriApi, type studioDetail } from "../../lib/tauriApi";
import { boundsOf, fitLabel, layoutTree, linkPath, sizes, type mindMapNode, type placedNode } from "./mindMapLayout";
import { StudioOutputMenu } from "./studioOutputMenu";
import viewStyles from "./studioView.module.css";
import practiceStyles from "./practiceView.module.css";
import styles from "./mindMapView.module.css";

// Font label per level: akar, topik utama, subtopik.
const levelFonts = ["600 16px", "600 14px", "400 14px"];
// Batas zoom kanvas.
const zoomRange = [0.3, 2.5];
// Jarak tepi kanvas saat fit, mengikuti node, dan di gambar PNG.
const margin = 32;
// Properti gaya yang disalin ke gambar PNG karena variabel CSS tidak ikut terbawa.
const exportedStyles = ["fill", "stroke", "stroke-width", "font-family", "font-size", "font-weight"];

type mindMapViewProps = {
  outputId: string;
  onClose: () => void;
  onExplain: (question: string) => void;
};

// Pandangan kanvas: geser dan skala.
type view = { x: number; y: number; scale: number };

// Membuat pengukur lebar teks per level dengan canvas, atau perkiraan jika canvas tidak tersedia.
function textMeasurer() {
  const context = document.createElement("canvas").getContext?.("2d") ?? null;
  const family = getComputedStyle(document.body).fontFamily || "sans-serif";
  return (text: string, depth: number) => {
    if (!context) return text.length * 7.5;
    context.font = `${levelFonts[Math.min(depth, 2)]} ${family}`;
    return context.measureText(text).width;
  };
}

// Menggambar ulang pohon yang terbuka ke PNG dengan tema aktif.
export async function renderPng(svg: SVGSVGElement, nodes: placedNode[]): Promise<number[]> {
  const bounds = boundsOf(nodes);
  const clone = svg.cloneNode(true) as SVGSVGElement;
  const source = svg.querySelectorAll("*");
  clone.querySelectorAll("*").forEach((element, index) => {
    const computed = getComputedStyle(source[index]);
    element.setAttribute("style", exportedStyles.map((name) => `${name}:${computed.getPropertyValue(name)}`).join(";"));
  });
  clone.querySelectorAll("[data-export=skip]").forEach((element) => element.remove());
  const width = Math.ceil(bounds.width + margin * 2);
  const height = Math.ceil(bounds.height + margin * 2);
  clone.querySelector("[data-view]")?.setAttribute("transform", `translate(${margin - bounds.left} ${margin - bounds.top})`);
  clone.setAttribute("width", String(width));
  clone.setAttribute("height", String(height));
  clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  const background = document.createElementNS("http://www.w3.org/2000/svg", "rect");
  background.setAttribute("width", "100%");
  background.setAttribute("height", "100%");
  background.setAttribute("fill", getComputedStyle(svg).backgroundColor);
  clone.insertBefore(background, clone.firstChild);
  const url = URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(clone)], { type: "image/svg+xml" }));
  try {
    const image = new Image();
    await new Promise((resolve, reject) => {
      image.onload = resolve;
      image.onerror = reject;
      image.src = url;
    });
    const canvas = document.createElement("canvas");
    canvas.width = width * 2;
    canvas.height = height * 2;
    const context = canvas.getContext("2d");
    context?.scale(2, 2);
    context?.drawImage(image, 0, 0);
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
    if (!blob) throw new Error("the image could not be created");
    return Array.from(new Uint8Array(await blob.arrayBuffer()));
  } finally {
    URL.revokeObjectURL(url);
  }
}

// Viewer satu Mind Map beserta navigasi dan export-nya.
export function MindMapView({ outputId, onClose, onExplain }: mindMapViewProps) {
  const { t } = useTranslation();
  const [detail, setDetail] = useState<studioDetail | null>(null);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set(["0"]));
  const [selected, setSelected] = useState("0");
  const [view, setView] = useState<view | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const dragRef = useRef<{ x: number; y: number } | null>(null);
  const measure = useMemo(textMeasurer, []);

  useEffect(() => {
    tauriApi
      .getStudioOutput(outputId)
      .then(setDetail)
      .catch((reason) => setNotice(String(reason)));
  }, [outputId]);

  const root = (detail?.contentJson as { root?: mindMapNode } | undefined)?.root;
  const nodes = useMemo(() => (root ? layoutTree(root, expanded, measure) : []), [root, expanded, measure]);
  const byId = useMemo(() => new Map(nodes.map((node) => [node.id, node])), [nodes]);
  const current = byId.get(selected) ?? nodes[0];

  // Menyesuaikan seluruh pohon ke kanvas tanpa memperbesar di atas skala normal.
  const fit = () => {
    const svg = svgRef.current;
    if (!svg || nodes.length === 0) return;
    const bounds = boundsOf(nodes);
    const scale = Math.max(zoomRange[0], Math.min(1, (svg.clientWidth - margin * 2) / bounds.width, (svg.clientHeight - margin * 2) / bounds.height));
    setView({
      scale,
      x: margin - bounds.left * scale,
      y: (svg.clientHeight - bounds.height * scale) / 2 - bounds.top * scale,
    });
  };

  useEffect(() => {
    if (view === null && nodes.length > 0) fit();
  });

  // Memperbesar atau memperkecil di sekitar satu titik kanvas.
  const zoom = (factor: number, pointX?: number, pointY?: number) =>
    setView((value) => {
      if (!value || !svgRef.current) return value;
      const scale = Math.min(zoomRange[1], Math.max(zoomRange[0], value.scale * factor));
      const originX = pointX ?? svgRef.current.clientWidth / 2;
      const originY = pointY ?? svgRef.current.clientHeight / 2;
      return { scale, x: originX - ((originX - value.x) * scale) / value.scale, y: originY - ((originY - value.y) * scale) / value.scale };
    });

  useEffect(() => {
    const svg = svgRef.current;
    if (!svg) return;
    // Ctrl + scroll atau pinch memperbesar di posisi kursor; scroll biasa menggeser kanvas.
    const onWheel = (event: WheelEvent) => {
      event.preventDefault();
      const box = svg.getBoundingClientRect();
      if (event.ctrlKey) zoom(Math.exp(-event.deltaY / 550), event.clientX - box.left, event.clientY - box.top);
      else setView((value) => value && { ...value, x: value.x - event.deltaX, y: value.y - event.deltaY });
    };
    svg.addEventListener("wheel", onWheel, { passive: false });
    return () => svg.removeEventListener("wheel", onWheel);
  }, [detail]);

  // Memilih node dan, jika diminta, menggeser kanvas agar node itu terlihat.
  const select = (id: string, follow: boolean) => {
    setSelected(id);
    const node = byId.get(id);
    const svg = svgRef.current;
    if (!follow || !node || !svg) return;
    setView((value) => {
      if (!value) return value;
      const left = node.x * value.scale + value.x;
      const right = (node.x + node.width) * value.scale + value.x;
      const top = (node.y - node.height / 2) * value.scale + value.y;
      const bottom = (node.y + node.height / 2 + 40) * value.scale + value.y;
      const dx = left < margin ? margin - left : right > svg.clientWidth - margin ? svg.clientWidth - margin - right : 0;
      const dy = top < margin ? margin - top : bottom > svg.clientHeight - margin ? svg.clientHeight - margin - bottom : 0;
      return dx || dy ? { ...value, x: value.x + dx, y: value.y + dy } : value;
    });
  };

  // Membuka atau menutup cabang satu node.
  const toggle = (id: string) =>
    setExpanded((value) => {
      const next = new Set(value);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  // Mengirim pertanyaan tentang node ke chat, dengan topik induk untuk subtopik.
  const ask = (node: placedNode) => {
    const parent = node.parentId ? byId.get(node.parentId) : undefined;
    onExplain(node.depth === 2 && parent ? t("mindMap.askSubtopic", { topic: node.label, parent: parent.label }) : t("mindMap.askTopic", { topic: node.label }));
  };

  // Navigasi pohon dengan panah, Home, End, dan Enter.
  const onKeyDown = (event: KeyboardEvent) => {
    if (!current) return;
    const index = nodes.indexOf(current);
    const firstChild = nodes.find((node) => node.parentId === current.id);
    if (event.key === "ArrowDown") select(nodes[Math.min(nodes.length - 1, index + 1)].id, true);
    else if (event.key === "ArrowUp") select(nodes[Math.max(0, index - 1)].id, true);
    else if (event.key === "Home") select(nodes[0].id, true);
    else if (event.key === "End") select(nodes[nodes.length - 1].id, true);
    else if (event.key === "ArrowRight") {
      if (current.hasChildren && !current.expanded) toggle(current.id);
      else if (firstChild) select(firstChild.id, true);
    } else if (event.key === "ArrowLeft") {
      if (current.expanded) toggle(current.id);
      else if (current.parentId) select(current.parentId, true);
    } else if (event.key === "Enter") ask(current);
    else return;
    event.preventDefault();
  };

  // Mulai menggeser kanvas saat drag dimulai di luar node.
  const onPointerDown = (event: PointerEvent<SVGSVGElement>) => {
    if ((event.target as Element).closest("[data-node]")) return;
    dragRef.current = { x: event.clientX, y: event.clientY };
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  // Menggeser kanvas mengikuti pointer selama drag.
  const onPointerMove = (event: PointerEvent<SVGSVGElement>) => {
    const start = dragRef.current;
    if (!start) return;
    dragRef.current = { x: event.clientX, y: event.clientY };
    setView((value) => value && { ...value, x: value.x + event.clientX - start.x, y: value.y + event.clientY - start.y });
  };

  // Menyimpan seluruh pohon yang terbuka sebagai PNG lewat dialog Simpan.
  const exportPng = async () => {
    setNotice(null);
    try {
      const path = await tauriApi.exportMindMapPng(outputId, await renderPng(svgRef.current as SVGSVGElement, nodes));
      if (path) setNotice(t("studio.exported", { path }));
    } catch (reason) {
      setNotice(String(reason));
    }
  };

  // Lebar label maksimum di dalam node.
  const labelWidth = (node: placedNode) => node.width - sizes.padX * 2 - (node.hasChildren && node.depth > 0 ? sizes.chevron : 0);

  return (
    <>
      <div className={viewStyles.header}>
        <IconButton icon="chevronLeft" label={t("studio.backToChat")} onClick={onClose} />
        <div className={practiceStyles.headerText}>
          <h2 className={practiceStyles.headerTitle}>{t("studio.mindMap")}</h2>
          {detail && <span className={practiceStyles.headerMeta}>{t("mindMap.meta", { count: detail.sourceCount })}</span>}
        </div>
        <Button icon="download" disabled={!root} onClick={() => void exportPng()}>
          {t("mindMap.exportPng")}
        </Button>
        <StudioOutputMenu
          outputId={outputId}
          kind="mindMap"
          title={detail?.title ?? null}
          onRenamed={(title) => setDetail((value) => value && { ...value, title })}
          onDeleted={onClose}
          onError={setNotice}
        />
      </div>
      {notice && (
        <p className={styles.notice} role="status">
          {notice}
        </p>
      )}
      <div className={styles.canvas}>
        <svg
          ref={svgRef}
          className={styles.svg}
          role="tree"
          aria-label={detail?.title ?? t("studio.mindMap")}
          aria-activedescendant={current ? `mindMap-${current.id}` : undefined}
          tabIndex={0}
          onKeyDown={onKeyDown}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={() => (dragRef.current = null)}
        >
          {view && (
            <g data-view transform={`translate(${view.x} ${view.y}) scale(${view.scale})`}>
              {nodes.map(
                (node) =>
                  node.parentId && <path key={`link-${node.id}`} className={styles.link} d={linkPath(byId.get(node.parentId) as placedNode, node)} />,
              )}
              {nodes.map((node) => (
                <g
                  key={node.id}
                  id={`mindMap-${node.id}`}
                  data-node
                  role="treeitem"
                  aria-level={node.depth + 1}
                  aria-selected={node.id === current?.id}
                  aria-expanded={node.hasChildren ? node.expanded : undefined}
                  aria-label={node.label}
                  className={styles.node}
                  onClick={() => select(node.id, false)}
                  onDoubleClick={() => ask(node)}
                >
                  <title>{node.label}</title>
                  <rect
                    className={node.depth === 0 ? styles.root : node.expanded ? styles.boxOpen : styles.box}
                    x={node.x}
                    y={node.y - node.height / 2}
                    width={node.width}
                    height={node.height}
                    rx={node.depth === 0 ? 12 : 10}
                  />
                  <text className={[styles.label, styles[`level${node.depth}`]].join(" ")} x={node.x + sizes.padX} y={node.y} dominantBaseline="central">
                    {fitLabel(node.label, labelWidth(node), (text) => measure(text, node.depth))}
                  </text>
                  {node.hasChildren && node.depth > 0 && (
                    <g
                      className={styles.chevron}
                      onClick={(event) => {
                        event.stopPropagation();
                        select(node.id, false);
                        toggle(node.id);
                      }}
                    >
                      <rect x={node.x + node.width - 32} y={node.y - 12} width={24} height={24} rx={6} />
                      <path d={node.expanded ? `M ${node.x + node.width - 18} ${node.y - 4} l -4 4 l 4 4` : `M ${node.x + node.width - 22} ${node.y - 4} l 4 4 l -4 4`} />
                    </g>
                  )}
                  {node.id === current?.id && (
                    <rect
                      data-export="skip"
                      className={styles.selection}
                      x={node.x - 1}
                      y={node.y - node.height / 2 - 1}
                      width={node.width + 2}
                      height={node.height + 2}
                      rx={node.depth === 0 ? 13 : 11}
                    />
                  )}
                </g>
              ))}
              {current && (
                <g data-export="skip" className={styles.hint} transform={`translate(${current.x} ${current.y + current.height / 2 + 8})`}>
                  <rect width={measure(t("mindMap.hint"), 2) * 0.86 + 24} height={28} rx={6} />
                  <text x={12} y={14} dominantBaseline="central">
                    {t("mindMap.hint")}
                  </text>
                </g>
              )}
            </g>
          )}
        </svg>
        <div className={styles.zoom}>
          <IconButton icon="plus" label={t("mindMap.zoomIn")} onClick={() => zoom(1.2)} />
          <IconButton icon="minus" label={t("mindMap.zoomOut")} onClick={() => zoom(1 / 1.2)} />
          <IconButton icon="expand" label={t("mindMap.fit")} onClick={fit} />
        </div>
      </div>
    </>
  );
}

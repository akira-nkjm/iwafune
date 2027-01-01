import { Fragment } from "react";
import { useT } from "@/i18n";
import type { V3 } from "@/kit/scene3d/types";
import { Formatted } from "@/quantity/Formatted";
import { ShapeFileError } from "./shape-file";
import type { ShapeNotice } from "./use-shape-files";

/** 外接箱の 3 辺（単位と桁はサーバーの整形） */
function Extent({ value }: { value: V3 }) {
  return (["x", "y", "z"] as const).map((axis, i) => (
    <Fragment key={axis}>
      {i > 0 && " × "}
      <Formatted si={value[i] ?? 0} dimension="Length" unit="mm" fallback="…" />
    </Fragment>
  ));
}

/** 描けなかった形状ファイルと、大きさが `size` と合わない形状ファイルの知らせ */
export function ShapeNotices({ notices }: { notices: readonly ShapeNotice[] }) {
  const L = useT().systems.layout3d.shapeFile;
  if (notices.length === 0) return null;
  return (
    <ul
      aria-label={L.notices}
      className="max-h-24 shrink-0 space-y-1 overflow-y-auto border-line border-b px-4 py-2 text-ink-2 text-xs"
    >
      {notices.map((n) =>
        n.kind === "failed" ? (
          <li key={n.file}>
            {L.failed(
              n.file,
              n.error instanceof ShapeFileError ? L.reason[n.error.reason] : n.error.message,
            )}
          </li>
        ) : (
          <li key={n.part}>
            {L.extent(n.part, n.file)} <Extent value={n.extent} />
            {L.envelope} <Extent value={n.size} />
            {L.check}
          </li>
        ),
      )}
    </ul>
  );
}

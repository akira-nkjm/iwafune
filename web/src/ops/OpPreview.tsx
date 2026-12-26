import type { Op } from "@/api/types";
import { useT } from "@/i18n";
import { CliCopyButton } from "@/kit/CliCopyButton";
import { refreshingDim } from "@/kit/feedback/Refreshable";
import { cn } from "@/lib/cn";
import { withNote } from "@/lib/design";
import { useOpCheck } from "./use-op-check";

/** 通常の形の枠。高さは固定（はみ出しは中でスクロール） */
const FRAME =
  "h-40 min-w-0 space-y-1.5 overflow-y-auto rounded-control border border-line bg-panel-2 p-2.5";

/**
 * 確定前のプレビュー: dry_run で同じ操作の CLI コマンドと変わるファイルを出す。弾かれたら理由を出す。
 * GUI でできることは CLI でもできることを、操作の前に確かめられるようにする。
 * 問い合わせ中は前の結果を薄くして出しておく。`compact` はコマンドを 1 行にまとめる（編集のたびに出る帯で、
 * コマンドの数が変わっても高さが変わらないように。2 つ目からは「ほか N 件」とし、全文はコピーと title で見る）。
 * 通常の形は高さを固定し、はみ出しは中でスクロールする（結果が届いたときに下のボタンが動いて、押そうとしたクリックが外れないように。#559）。
 */
export function OpPreview({
  ops,
  revision,
  compact = false,
  reserve = false,
}: {
  ops: Op[] | null;
  /** `ops` を作るのに読んだ設計の revision（確定にも渡すとき） */
  revision?: string;
  compact?: boolean;
  /** 操作がまだ無い間も、通常の形の枠（高さ）を空けておく。操作が決まったとき、下のボタンが動かないように */
  reserve?: boolean;
}) {
  const t = useT();
  const check = useOpCheck(ops, revision);
  if (!ops || ops.length === 0) {
    return reserve && !compact ? (
      <div className={cn(FRAME, "text-ink-3")}>
        <span className="font-medium text-ink-2 text-xs">{t.cli.sameOp}</span>
        <p className="font-mono text-[11.5px]">—</p>
      </div>
    ) : null;
  }
  const cli = check.result?.cli ?? [];
  const changed = check.result?.changed ?? [];
  const waiting = check.pending && cli.length === 0;
  // 外で設計が進んだ件は、理由の文ではなく決めた文を出す（読み直している間は中立の文、回復できなかったら読み直すボタン）
  const revisionText =
    check.revision === "reloading"
      ? t.cli.changedElsewhereReloading
      : check.revision === "stale"
        ? t.cli.changedElsewhere
        : null;
  const reloadButton = check.revision === "stale" && (
    <button
      type="button"
      onClick={check.reload}
      className="shrink-0 rounded-control border border-line px-1.5 py-0.5 text-[11px] text-ink-2 hover:bg-panel"
    >
      {t.cli.reload}
    </button>
  );
  return (
    <div
      className={cn(
        "min-w-0 rounded-control border border-line bg-panel-2 transition-opacity",
        compact ? "space-y-1 px-2.5 py-2" : FRAME,
        refreshingDim(check.pending && cli.length > 0),
      )}
    >
      {compact ? (
        <div className="flex items-center gap-2">
          <span className="shrink-0 font-medium text-ink-2 text-xs">{t.cli.sameOp}</span>
          {revisionText ? (
            <span
              title={revisionText}
              className={cn(
                "min-w-0 flex-1 truncate text-[11.5px]",
                check.revision === "stale" ? "text-warn-ink" : "text-ink-3",
              )}
            >
              {revisionText}
            </span>
          ) : check.previewError ? (
            <span className="min-w-0 flex-1 truncate text-[11.5px] text-neg-ink">
              {check.previewError}
            </span>
          ) : (
            <code
              title={cli.join("\n")}
              className="min-w-0 flex-1 truncate font-mono text-[11.5px] text-ink-2"
            >
              {waiting ? t.cli.checking : (cli[0] ?? "—")}
            </code>
          )}
          {cli.length > 1 && (
            <span className="shrink-0 text-[11px] text-ink-3">{t.cli.more(cli.length - 1)}</span>
          )}
          {reloadButton}
          <CliCopyButton cli={cli} className="shrink-0" />
        </div>
      ) : (
        <>
          <div className="flex items-center justify-between gap-2">
            <span className="font-medium text-ink-2 text-xs">{t.cli.sameOp}</span>
            <CliCopyButton cli={cli} />
          </div>
          {revisionText ? (
            <div className="flex items-center justify-between gap-2">
              <p
                className={cn(
                  "text-[11.5px]",
                  check.revision === "stale" ? "text-warn-ink" : "text-ink-3",
                )}
              >
                {revisionText}
              </p>
              {reloadButton}
            </div>
          ) : check.previewError ? (
            <p className="text-[11.5px] text-neg-ink">{check.previewError}</p>
          ) : (
            <pre className="max-h-28 overflow-auto whitespace-pre-wrap font-mono text-[11.5px] text-ink-2">
              {waiting ? t.cli.checking : cli.join("\n") || "—"}
            </pre>
          )}
        </>
      )}
      {changed.length > 0 ? (
        <details className="text-[11px] text-ink-3">
          <summary className="cursor-pointer truncate">
            {t.cli.changedFiles}{" "}
            {changed.map((c) => withNote(c.path, t.cli.change[c.change])).join(", ")}
          </summary>
          <pre className="mt-1 max-h-40 overflow-auto whitespace-pre font-mono text-[11px] text-ink-2">
            {changed.map((c) => c.diff).join("\n")}
          </pre>
        </details>
      ) : (
        // 1 行にまとめるときは、結果が来る前から「変わるファイル」の 1 行ぶんを空けておく
        compact && (
          <p aria-hidden="true" className="text-[11px]">
            {" "}
          </p>
        )
      )}
      {check.result?.removed.map((r) => (
        <p key={r.path} className="text-[11px] text-warn-ink">
          {t.cli.removedKeys(r.path, r.keys.join(", "))}
        </p>
      ))}
      {check.result?.diagnostics
        .filter((d) => d.severity !== "info")
        .map((d) => (
          <p key={`${d.code}-${d.path}-${d.message}`} className="text-[11px] text-warn-ink">
            {d.path ? `${d.path}: ` : ""}
            {d.message}
          </p>
        ))}
    </div>
  );
}

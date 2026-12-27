import { useRef, useState } from "react";
import { ApiError } from "@/api/client";
import { useApplyOps } from "@/api/ops";
import { useSaveShapeFile } from "@/api/shapes";
import type { PartRow } from "@/api/types";
import { useT } from "@/i18n";
import { DetailSection } from "@/kit/detail/DetailSection";
import { Working } from "@/kit/feedback/Working";
import { Button } from "@/ui/button";
import { parseShapeFile, ShapeFileError } from "./shape-file";
import { SHAPE_ACCEPT, shapeName, toGlb } from "./step/import-shape";

type State =
  | { kind: "idle" }
  | { kind: "working" }
  /** 同じ名前の違うファイルがある。置き換えるかを尋ねる */
  | { kind: "exists"; file: string; glb: ArrayBuffer }
  | { kind: "failed"; file: string; error: Error };

/**
 * 選んだ部品の形状ファイル: STEP か GLB を選ぶと、GLB にして設計の `shapes/` に保存し、部品の `shape_file` に名前を書く。
 * 描けないファイルは、保存する前に断る。
 */
export function ShapeFileSection({ part }: { part: PartRow }) {
  const L = useT().systems.layout3d.shapeFile;
  const input = useRef<HTMLInputElement>(null);
  const saveShapeFile = useSaveShapeFile();
  const apply = useApplyOps();
  const [state, setState] = useState<State>({ kind: "idle" });
  const value = part.values.shape_file?.value;
  const current = value?.type === "text" && value.value !== "" ? value.value : null;

  const save = async (file: string, glb: ArrayBuffer, replace: boolean) => {
    setState({ kind: "working" });
    try {
      await saveShapeFile(file, glb, replace);
    } catch (e) {
      if (e instanceof ApiError && e.code === "already_exists")
        setState({ kind: "exists", file, glb });
      else setState({ kind: "failed", file, error: asError(e) });
      return;
    }
    setState({ kind: "idle" });
    if (file !== current)
      apply.mutate({
        ops: [
          {
            op: "set_value",
            part: part.id,
            attr: "shape_file",
            state: null,
            value: { type: "text", data: file },
            from: null,
          },
        ],
        summary: L.summary(part.id, file),
      });
  };

  const choose = async (source: File) => {
    setState({ kind: "working" });
    try {
      const glb = await toGlb(source);
      (await parseShapeFile(glb)).dispose();
      await save(shapeName(source.name, part.id), glb, false);
    } catch (e) {
      setState({ kind: "failed", file: source.name, error: asError(e) });
    }
  };

  const busy = state.kind === "working" || apply.isPending;
  return (
    <DetailSection title={L.title}>
      <div className="space-y-2 px-3 py-2 text-xs">
        <p className="text-ink-2">{current ? `shapes/${current}` : L.none}</p>
        <input
          ref={input}
          type="file"
          accept={SHAPE_ACCEPT}
          aria-label={L.choose}
          className="hidden"
          onChange={(e) => {
            const file = e.target.files?.[0];
            // 同じファイルを選び直しても、もう一度取り込めるように空へ戻す
            e.target.value = "";
            if (file) void choose(file);
          }}
        />
        <Button size="sm" variant="outline" disabled={busy} onClick={() => input.current?.click()}>
          {L.choose}
        </Button>
        <p className="text-ink-3">{L.hint}</p>
        {state.kind === "working" && <Working label={L.working} />}
        {state.kind === "failed" && (
          <p role="alert" className="text-neg-ink">
            {L.importFailed(
              state.file,
              state.error instanceof ShapeFileError
                ? L.reason[state.error.reason]
                : state.error.message,
            )}
          </p>
        )}
        {state.kind === "exists" && (
          <div role="alert" className="space-y-2">
            <p>{L.exists(state.file)}</p>
            <div className="flex gap-2">
              <Button
                size="sm"
                variant="outline"
                onClick={() => void save(state.file, state.glb, true)}
              >
                {L.replace}
              </Button>
              <Button size="sm" variant="ghost" onClick={() => setState({ kind: "idle" })}>
                {L.cancel}
              </Button>
            </div>
          </div>
        )}
      </div>
    </DetailSection>
  );
}

const asError = (e: unknown) => (e instanceof Error ? e : new Error(String(e)));

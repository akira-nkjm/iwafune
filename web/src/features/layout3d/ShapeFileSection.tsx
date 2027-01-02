import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { ApiError } from "@/api/client";
import { useApplyOps } from "@/api/ops";
import { shapeFileOf, useLatestShapeFile, useSaveShapeFile, useShapeImport } from "@/api/shapes";
import type { PartRow } from "@/api/types";
import { useT } from "@/i18n";
import { DetailSection } from "@/kit/detail/DetailSection";
import { Working } from "@/kit/feedback/Working";
import { Button } from "@/ui/button";
import { parseShapeFile, ShapeFileError } from "./shape-file";
import { SHAPE_ACCEPT, shapeName, toGlb } from "./step/import-shape";

type State =
  | { kind: "idle" }
  /** 同じ名前の違うファイルがある。置き換えるかを尋ねる */
  | { kind: "exists"; file: string; glb: ArrayBuffer }
  | { kind: "failed"; file: string; error: Error };

/**
 * 選んだ部品の形状ファイル: STEP か GLB を選ぶと、GLB にして設計の `shapes/` に保存し、部品の `shape_file` に名前を書く。
 * 描けないファイルは、保存する前に断る。取り込みの途中で別の部品を選ぶか画面を離れると、この欄は消えるが取り込みは続くので、
 * そのあとの失敗と置き換えの確認は通知で出す。
 */
export function ShapeFileSection({ part }: { part: PartRow }) {
  const L = useT().systems.layout3d.shapeFile;
  const input = useRef<HTMLInputElement>(null);
  const saveShapeFile = useSaveShapeFile();
  const apply = useApplyOps();
  // 途中で別の部品を選んで戻っても、取り込みが終わるまでは次を選ばせない（古い取り込みが、後から選んだ形を上書きしないように）
  const { run, importing } = useShapeImport(part.id);
  const [state, setState] = useState<State>({ kind: "idle" });
  const mounted = useRef(false);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const latestShapeFile = useLatestShapeFile();
  const current = shapeFileOf(part);

  const failure = (file: string, error: Error) =>
    L.importFailed(file, error instanceof ShapeFileError ? L.reason[error.reason] : error.message);

  const fail = (file: string, error: Error) => {
    if (mounted.current) setState({ kind: "failed", file, error });
    else toast.error(L.titleOf(part.id), { description: failure(file, error) });
  };

  const askToReplace = (file: string, glb: ArrayBuffer) => {
    if (mounted.current) {
      setState({ kind: "exists", file, glb });
      return;
    }
    toast(L.titleOf(part.id), {
      description: L.exists(file),
      // 答えるまで消さない
      duration: Number.POSITIVE_INFINITY,
      action: { label: L.replace, onClick: () => run(() => save(file, glb, true)) },
      cancel: { label: L.cancel, onClick: () => {} },
    });
  };

  const save = async (file: string, glb: ArrayBuffer, replace: boolean) => {
    setState({ kind: "idle" });
    try {
      await saveShapeFile(file, glb, replace);
    } catch (e) {
      if (e instanceof ApiError && e.code === "already_exists") askToReplace(file, glb);
      else fail(file, asError(e));
      return;
    }
    // 待っている間（通知の答えなど）に、部品の形状ファイルが替わっていることがある
    if (file === latestShapeFile(part.id)) return;
    await apply
      .mutateAsync({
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
      })
      // 失敗の知らせは mutation が出す
      .catch(() => {});
  };

  const choose = async (source: File) => {
    setState({ kind: "idle" });
    try {
      const glb = await toGlb(source);
      (await parseShapeFile(glb)).dispose();
      await save(shapeName(source.name, part.id), glb, false);
    } catch (e) {
      fail(source.name, asError(e));
    }
  };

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
            if (file) run(() => choose(file));
          }}
        />
        <Button
          size="sm"
          variant="outline"
          disabled={importing}
          onClick={() => input.current?.click()}
        >
          {L.choose}
        </Button>
        <p className="text-ink-3">{L.hint}</p>
        {importing && <Working label={L.working} />}
        {state.kind === "failed" && (
          <p role="alert" className="text-neg-ink">
            {failure(state.file, state.error)}
          </p>
        )}
        {state.kind === "exists" && (
          <div role="alert" className="space-y-2">
            <p>{L.exists(state.file)}</p>
            <div className="flex gap-2">
              <Button
                size="sm"
                variant="outline"
                onClick={() => run(() => save(state.file, state.glb, true))}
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

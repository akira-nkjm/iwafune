import type { ReactNode } from "react";
import { useApplyOps } from "@/api/ops";
import type { ApplyResult, Op } from "@/api/types";
import { useT } from "@/i18n";
import { cn } from "@/lib/cn";
import { Button } from "@/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/ui/dialog";
import { OpPreview } from "./OpPreview";
import { useOpCheck } from "./use-op-check";

/**
 * 開閉の要求を通すか。送信中に閉じて元の画面の編集に戻ると、送った変更（名前の変更など）が済んだあとに
 * その編集が食い違う（旧 ID の未保存の編集が取り残される）ので、送信中は閉じる要求を無視する。
 */
export function guardOpenChange(
  applying: boolean,
  onOpenChange: (open: boolean) => void,
): (next: boolean) => void {
  return (next) => {
    if (!applying || next) onOpenChange(next);
  };
}

/**
 * 編集のダイアログの共通形: フォーム + 同じ操作の CLI（dry_run）+ 確定。
 * ops が null の間は確定できない（入力が足りない・不正）。確定すると Op を送り、成功したら閉じる。
 */
export function OpDialog({
  open,
  onOpenChange,
  title,
  description,
  children,
  ops,
  revision,
  summary,
  confirmLabel,
  destructive,
  wide,
  onBeforeApply,
  onDone,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: ReactNode;
  children?: ReactNode;
  ops: Op[] | null;
  /** `ops` を作るのに読んだ設計の revision。検査も確定もこれで行う。省くと、そのときにキャッシュにある設計のもの */
  revision?: string;
  summary: string;
  confirmLabel?: string;
  destructive?: boolean;
  wide?: boolean;
  /** 送る直前（設計の再読込の前）に呼ぶ。消すものを見ている画面が、消えたものを読みに行かないよう移るのに使う */
  onBeforeApply?: () => void;
  /** 成功して閉じたあとに呼ぶ（サーバーの結果。名前の変更の確定した ID は `renamed`） */
  onDone?: (result: ApplyResult) => void;
}) {
  const t = useT();
  const apply = useApplyOps();
  // 確定できるのは dry_run が通ったときだけ（規則はサーバーが持つ）
  // 成功したあとは検査もプレビューも止める。成功で設計が読み直されて revision が進んでも、閉じるまでの間に
  // 同じ Op の dry_run を新しい revision へ取り直さない（消した対象は 404、足した対象は 409 になる）
  const live = open && !apply.isSuccess;
  // 送っている間は、送ったものを出しておく（確定で設計が進んで呼び手の ops が変わっても、閉じるまで表示を替えない）
  const shown = apply.isPending ? apply.variables.ops : ops;
  const check = useOpCheck(live ? shown : null, revision);
  const submit = () => {
    if (!ops) return;
    onBeforeApply?.();
    // 設計の再読込で詳細が消えても、閉じる処理と選び直しを最後まで実行する。
    void apply.mutateAsync({ ops, summary, revision }).then(
      (result) => {
        onOpenChange(false);
        onDone?.(result);
      },
      // エラー表示は mutation の状態に任せ、ダイアログは開いたままにする。
      () => {},
    );
  };
  return (
    <Dialog open={open} onOpenChange={guardOpenChange(apply.isPending, onOpenChange)}>
      <DialogContent className={cn(wide ? "sm:max-w-2xl" : "sm:max-w-md")}>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          {description && <DialogDescription>{description}</DialogDescription>}
        </DialogHeader>
        <form
          className="grid min-w-0 grid-cols-1 gap-3"
          onSubmit={(e) => {
            e.preventDefault();
            submit();
          }}
        >
          {children}
          {live && <OpPreview ops={shown} revision={revision} reserve />}
          {apply.isError && <p className="text-neg-ink text-xs">{apply.error.message}</p>}
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={apply.isPending}
              onClick={() => onOpenChange(false)}
            >
              {t.common.cancel}
            </Button>
            <Button
              type="submit"
              variant={destructive ? "destructive" : "default"}
              disabled={!check.ok || apply.isPending}
            >
              {apply.isPending ? t.common.applying : (confirmLabel ?? t.common.apply)}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

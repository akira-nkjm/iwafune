import {
  type QueryClient,
  type UseMutationOptions,
  useIsMutating,
  useMutation,
  useMutationState,
  useQueryClient,
} from "@tanstack/react-query";
import { toast } from "sonner";
import { getT, localized } from "@/i18n";
import { attrDef, keepsFrame, paramPath } from "@/lib/design";
import { clearFieldErrors, setFieldErrors } from "@/lib/field-errors";
import { copyText, recordChange } from "@/lib/history";
import { ApiError, api, seg } from "./client";
import { keys, type Retired, retiredBy } from "./keys";
import { currentRevision, q } from "./queries";
import { refreshDerived } from "./refresh";
import type {
  ApplyRequest,
  ApplyResult,
  BudgetKind,
  BudgetView,
  CatalogItemView,
  CommandText,
  DesignView,
  Op,
  PartRow,
  PlaceBodyRequest,
  SetText,
  UnsetText,
} from "./types";

/** 編集の説明（トーストと変更履歴の見出し） */
export interface OpsRequest {
  ops: Op[];
  summary: string;
  /** `ops` を作るのに読んだ設計の revision。省くと、送るときにキャッシュにある設計のもの */
  revision?: string;
}

/** Op が触るパラメーターのパス（欄のエラーを消すため） */
function opPaths(ops: readonly Op[], design: DesignView | undefined): string[] {
  return ops.flatMap((o) => {
    if (o.op === "set_value" || o.op === "unset_value")
      return [
        paramPath(design?.parts.find((p) => p.id === o.part) ?? { paths: {} }, o.attr, o.state),
      ];
    if (o.op === "set_setting") return [o.path];
    return [];
  });
}

/**
 * トーストに変化を出すバジェット: すべての種類（一覧は API の `DefsView.budget_kinds`。設計をまだ読んでいなければ出さない）。
 * そのうち、編集の前に読んであったものだけを比べる
 */
function budgetKinds(qc: QueryClient): readonly BudgetKind[] {
  return qc.getQueryData<DesignView>(keys.design)?.defs.budget_kinds ?? [];
}

/** 編集の前のバジェットの合計（種類 → 表示文字列） */
type Snapshot = ReadonlyMap<BudgetKind, string>;

function snapshot(qc: QueryClient): Snapshot {
  const s = new Map<BudgetKind, string>();
  for (const k of budgetKinds(qc)) {
    const b = qc.getQueryData<BudgetView>(keys.budget(k));
    if (b?.total) s.set(k, b.total.display);
  }
  return s;
}

/** 編集を送る前に読んであったもの */
interface Before {
  totals: Snapshot;
  /** 編集のもとにした設計の revision（サーバーに送るもの） */
  revision: string | null;
}

/** 変わったバジェットを「質量: 10.84 kg → 10.86 kg」の行にする（表示文字列を並べるだけ） */
async function deltas(qc: QueryClient, before: Snapshot): Promise<string[]> {
  const lines: string[] = [];
  for (const [k, was] of before) {
    const now = await qc.fetchQuery(q.budget(k)).catch(() => null);
    const total = now?.total?.display;
    if (now && total && total !== was)
      lines.push(`${localized(now.label, now.label_en)}: ${was} → ${total}`);
  }
  return lines;
}

/** 編集が通ったとき: 無効化・変更履歴・バジェットの変化と「CLI としてコピー」付きのトースト */
async function onApplied(
  qc: QueryClient,
  r: ApplyResult,
  summary: string,
  paths: string[],
  before: Snapshot,
  retired?: Retired,
) {
  clearFieldErrors(paths);
  recordChange({ summary, cli: r.cli, files: r.changed.map((c) => c.path) });
  await refreshDerived(qc, retired);
  const lines = await deltas(qc, before);
  if (lines.length === 0 && r.changed.length > 0)
    lines.push(getT().ops.changed(r.changed.map((c) => c.path).join(", ")));
  const warns = r.diagnostics.filter((d) => d.severity !== "info").length;
  if (warns > 0) lines.push(getT().ops.warnings(warns));
  toast.success(summary, {
    description: lines.join("\n"),
    action:
      r.cli.length > 0
        ? { label: getT().cli.copy, onClick: () => void copyText(r.cli.join("\n")) }
        : undefined,
  });
}

/** 編集が弾かれたとき: 版ずれなら読み直し、検証エラーなら欄の下に理由を出す */
async function onRejected(qc: QueryClient, e: ApiError, summary: string, paths: string[]) {
  if (e.revisionConflict) {
    await refreshDerived(qc);
    toast.error(getT().ops.conflict, { description: getT().ops.conflictDetail });
    return;
  }
  const located = e.diagnostics.flatMap((d) =>
    d.path ? [{ path: d.path, message: d.message }] : [],
  );
  // 診断にパスが無ければ、送った Op のパスにエラー文を付ける（どの欄の編集が弾かれたかを欄の下に出す）
  setFieldErrors(
    located.length > 0 ? located : paths.map((path) => ({ path, message: e.message })),
  );
  toast.error(getT().ops.failed(summary), {
    description: [e.message, ...e.diagnostics.map((d) => `${d.path ?? d.code}: ${d.message}`)]
      .slice(0, 5)
      .join("\n"),
  });
}

/**
 * 編集ごとの、もとにした設計の revision。`onMutate` で決めて `mutationFn` で送る。`onMutate` の結果は `mutationFn` に渡らず、
 * 間に設計を読み直すことがあるので、それぞれがキャッシュを読むと、記録した revision と送る revision がずれる
 */
const bases = new WeakMap<object, string | null>();

/** 編集のもとにした設計の revision を決めて残す。編集が持っていなければ、キャッシュにある設計のもの */
function fixBase(qc: QueryClient, req: { revision?: string }): string | null {
  const revision = req.revision ?? currentRevision(qc);
  bases.set(req, revision);
  return revision;
}

/** `fixBase` で決めた revision（設計をまだ読んでいなければ null）。`onMutate` を通っていなければ、いま決める */
function baseOf(qc: QueryClient, req: { revision?: string }): string | null {
  const revision = bases.get(req);
  return revision === undefined ? fixBase(qc, req) : revision;
}

/** 編集の mutation の設定（送り先だけが違う。`useEdit` と、hook を通さない検査が使う） */
export function editOptions<R extends { summary: string; revision?: string }>(
  qc: QueryClient,
  send: (req: R, revision: string | null) => Promise<ApplyResult>,
  pathsOf: (req: R) => string[],
  retiredOf?: (req: R) => Retired,
): UseMutationOptions<ApplyResult, ApiError, R, Before> {
  return {
    mutationKey: keys.applyOps,
    onMutate: (req) => ({ totals: snapshot(qc), revision: fixBase(qc, req) }),
    mutationFn: (req) => send(req, baseOf(qc, req)),
    onSuccess: (r, req, before) =>
      onApplied(qc, r, req.summary, pathsOf(req), before?.totals ?? new Map(), retiredOf?.(req)),
    onError: (e, req) => onRejected(qc, e, req.summary, pathsOf(req)),
  };
}

/** 編集の mutation の共通形（送り先だけが違う） */
function useEdit<R extends { summary: string; revision?: string }>(
  send: (req: R, revision: string | null) => Promise<ApplyResult>,
  pathsOf: (req: R) => string[],
) {
  const qc = useQueryClient();
  return useMutation<ApplyResult, ApiError, R, Before>(editOptions(qc, send, pathsOf));
}

/** Op を POST /ops で送る mutation の設定（`useApplyOps` と、hook を通さない検査が使う） */
export function applyOpsOptions(qc: QueryClient) {
  return editOptions<OpsRequest>(
    qc,
    ({ ops }, revision) => {
      const body: ApplyRequest = {
        ops,
        base_revision: revision,
        dry_run: false,
      };
      return api<ApplyResult>("/ops", { method: "POST", body });
    },
    (req) => opPaths(req.ops, qc.getQueryData<DesignView>(keys.design)),
    // 消した・名前を変えた対象の問い合わせは読み直さない（画面がまだ古い対象を見ている間に 404 になる）
    (req) => retiredBy(req.ops),
  );
}

/** Op を POST /ops で送る唯一の hook */
export function useApplyOps() {
  const qc = useQueryClient();
  return useMutation(applyOpsOptions(qc));
}

/** 人が打った文字列で 1 つの値を書き換える（部品の値とフィールド・設定の表・カタログ品の値とフィールドなど） */
export interface SetTextEdit {
  /** カタログ品の ID。あれば path は品のパラメーターパス（API の `paths` の値）かフィールド名（`label` など） */
  item?: string | null;
  path: string;
  value: string;
  summary: string;
  /** 欄が出していた値。版を取った設計の値と比べる（`shownMoved`） */
  shown?: { owner: AttrOwner; attr: string };
}

/**
 * 欄に出ていた値から保存すると、版を取った設計にある他の編集を気づかずに消すか。
 * 部品の詳細（`GET /parts/{id}`）は設計（`GET /design`）と別に届くので、設計だけが先に新しくなると、古い表と新しい版の
 * 組になり、service の版の検査では他の編集を消すことに気づけない。
 * 止めるのは、打った文字列に出ないものが消える場合だけ: 設計のベクトルかノズルに、文字列では残せない座標系が書かれている
 * とき（どの欄から送っても）と、表全体を置き換えるノズルが欄の表と違うとき。1 つの値を打ち直すほかの欄は、打った値で
 * 置き換えるのが意図どおり。
 */
function shownMoved(
  design: DesignView | undefined,
  { owner, attr }: NonNullable<SetTextEdit["shown"]>,
) {
  if (!design) return false;
  const list = owner.kind === "part" ? design.parts : design.catalog;
  const now = list.find((x) => x.id === owner.owner.id)?.values[attr];
  const was = owner.owner.values[attr];
  // 単位の読めない値は型が `unset` で届くので、値ではなく属性の定義で見分ける
  const kind = attrDef(design.defs, attr)?.input.kind;
  if ((kind === "vector" || kind === "nozzles") && keepsFrame(now)) return true;
  const table = kind === "nozzles";
  return table && JSON.stringify(was?.value) !== JSON.stringify(now?.value);
}

/** 人が打ったパスの値を消す（部品の上書き・カタログ品の値・フィールド・設定など） */
export interface UnsetTextEdit {
  /** カタログ品の ID。あれば path は品のパラメーターパス（API の `paths` の値）かフィールド名 */
  item?: string | null;
  path: string;
  summary: string;
}

/** 文字列を service で Op にしてから（適用はしない）`POST /ops` で送る */
async function sendText(
  uri: "/ops/from_text" | "/ops/unset_from_text",
  text: SetText | UnsetText,
  revision: string | null,
): Promise<ApplyResult> {
  const op = await api<Op>(uri, { method: "POST", body: text });
  const body: ApplyRequest = { ops: [op], base_revision: revision, dry_run: false };
  return api<ApplyResult>("/ops", { method: "POST", body });
}

/**
 * 打った文字列を `POST /ops/from_text` で Op にしてから `POST /ops` で送る。値の型（整数・小数・量・真偽・一覧・
 * ベクトル・範囲）と不確かさを決めるのは `fune set`・`fune catalog set` と同じ service の関数（ここでは型を決めない）。
 */
export function useSetText() {
  return useMutation(setTextOptions(useQueryClient()));
}

/** `useSetText` の mutation の設定（hook を通さない検査も使う） */
export function setTextOptions(qc: QueryClient) {
  return editOptions<SetTextEdit>(
    qc,
    async ({ item, path, value, shown }, revision) => {
      if (shown && shownMoved(qc.getQueryData<DesignView>(keys.design), shown))
        throw new ApiError(409, "revision_conflict", getT().ops.conflict);
      const text: SetText = {
        item: item ?? null,
        path,
        value,
        source: null,
        at: null,
        note: null,
        min: null,
        max: null,
        ops: [],
      };
      return sendText("/ops/from_text", text, revision);
    },
    ({ path }) => [path],
  );
}

/** 属性の値を持つもの（部品・カタログ品）。パスは API の `paths`（`RW_X.power.on`・`local/rw_10mNms.power.on`） */
export type AttrOwner =
  | { kind: "part"; owner: Pick<PartRow, "id" | "paths" | "values"> }
  | { kind: "catalog"; owner: Pick<CatalogItemView, "id" | "paths" | "values"> };

/**
 * 属性の値の欄の編集（部品・カタログ品で共通の送り口）。打った文字列とパラメーターパスをそのまま
 * `useSetText`・`useUnsetText` に渡す（値の型は `fune set`・`fune catalog set` と同じ service が決める）。
 */
export function useAttrEdit(target: AttrOwner) {
  const setText = useSetText();
  const unsetText = useUnsetText();
  const item = target.kind === "catalog" ? target.owner.id : null;
  return {
    /** 保存が通ったかを返す（弾かれた理由は mutation が欄の下とトーストに出す） */
    set: (attr: string, state: string | null, value: string): Promise<boolean> => {
      const path = paramPath(target.owner, attr, state);
      const summary = getT().quantity.setSummary(path, value);
      return setText
        .mutateAsync({ item, path, value, summary, shown: { owner: target, attr } })
        .then(
          () => true,
          () => false,
        );
    },
    unset: (attr: string, state: string | null = null) => {
      const path = paramPath(target.owner, attr, state);
      const t = getT();
      const summary = item ? t.catalog.summaryUnset(path) : t.components.attr.unsetSummary(path);
      unsetText.mutate({ item, path, summary });
    },
  };
}

/**
 * 消す先のパスを `POST /ops/unset_from_text` で Op にしてから `POST /ops` で送る。属性の値・フィールド・設定のどれを
 * 消すかを決めるのは `fune unset`・`fune catalog unset` と同じ service の関数。
 */
export function useUnsetText() {
  return useEdit<UnsetTextEdit>(
    ({ item, path }, revision) =>
      sendText("/ops/unset_from_text", { item: item ?? null, path }, revision),
    ({ path }) => [path],
  );
}

/** 名詞のコマンドに打った引数で編集する（ネットの欄・配置の欄など） */
export interface CommandEdit {
  command: CommandText;
  summary: string;
  /** 欄の名前（API が返したパス。弾かれた理由をその欄の下に出す） */
  paths?: string[];
}

/**
 * 欄に打った文字列を `fune net set`・`fune part place` などと同じ引数の形のまま `POST /ops/from_command` で Op にしてから
 * `POST /ops` で送る。量・ベクトル・割合・一覧の読み方は CLI と同じ service の関数（ここでは読まない）。
 */
export function useCommandText() {
  return useEdit<CommandEdit>(
    async ({ command }, revision) => {
      const ops = await api<Op[]>("/ops/from_command", { method: "POST", body: command });
      const body: ApplyRequest = { ops, base_revision: revision, dry_run: false };
      return api<ApplyResult>("/ops", { method: "POST", body });
    },
    ({ paths }) => paths ?? [],
  );
}

/** 3D で動かした機体座標の位置・姿勢を送る（取付点に対する相対の Place への換算は service が行う） */
export interface PlaceBodyEdit {
  part: string;
  position: PlaceBodyRequest["position"];
  orientation: PlaceBodyRequest["orientation"];
  configuration?: PlaceBodyRequest["configuration"];
  summary: string;
}

export function usePlaceBody() {
  return useEdit<PlaceBodyEdit>(
    ({ part, position, orientation, configuration }, revision) => {
      const body: Omit<PlaceBodyRequest, "configuration"> &
        Partial<Pick<PlaceBodyRequest, "configuration">> = {
        position,
        orientation,
        configuration: configuration ?? undefined,
        on: null,
        point: null,
        base_revision: revision,
        dry_run: false,
      };
      return api<ApplyResult>(`/parts/${seg(part)}/place_body`, { method: "POST", body });
    },
    () => [],
  );
}

/**
 * Op の確定の最中か。確定が成功すると設計を読み直して revision が進むが、その間も確定したダイアログは開いている。
 * revision が入ったキーの問い合わせ（dry_run）を、この間は新しい revision で取り直さないために見る
 * （取り直すと、消した対象が無くて 404、足した対象が既にあって 409 になる）。
 */
export function useApplying(): boolean {
  return useIsMutating({ mutationKey: keys.applyOps }) > 0;
}

/**
 * `revision` の設計をもとに送った編集が、まだ終わっていないか。読み直した新しい設計を描けば、ほかの導出データの読み直しを
 * 待たずに false になる。その間に同じ設計を元にした編集を送ると版ずれで弾かれるので、始めさせないために見る。
 */
export function useEditingFrom(revision: string | undefined): boolean {
  const from = useMutationState({
    filters: { mutationKey: keys.applyOps, status: "pending" },
    select: (m) => (m.state.context as Before | undefined)?.revision,
  });
  return revision !== undefined && from.includes(revision);
}

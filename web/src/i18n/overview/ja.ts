/** 概要のページの文言（日本語） */
export const overviewJa = {
  overview: {
    title: "概要",
    subtitle: (name: string, parts: number, modes: number, nets: number, cases: number) =>
      `${name} · 部品 ${parts} · モード ${modes} · ネット ${nets} · ケース ${cases}`,
    massMargin: "質量余裕",
    massTotal: (v: string) => `合計 ${v}`,
    massDryWet: (dry: string, wet: string) => `乾燥 ${dry} · 推薬込み ${wet}`,
    massBudget: "質量のバジェット",
    limit: (v: string) => `上限 ${v}`,
    consumption: (v: string) => `消費 ${v}`,
    allInRange: "すべて範囲内",
    nodesToCheck: (n: number) => `${n} 節点が要確認`,
    diagnostics: "診断",
    diagCounts: (e: number, w: number, i: number) => `エラー ${e} · 警告 ${w} · 情報 ${i}`,
    seeAll: "すべて見る",
    noProblems: "問題はありません",
    budgetError: (kind: string, msg: string) => `${kind} のバジェットを読めません: ${msg}`,
    budgetTitle: (label: string) => `${label}のバジェット`,
    budgetRetention: (duration: string) => ` · 保持期間 ${duration}`,
    budgetHarnessAllowance: "ハーネス質量の暫定見積もり",
    budgetHarness: "ハーネス",
    budgetHarnessSoFar: (mass: string) =>
      `質量が分かっているハーネスの記録は、合わせて ${mass} です。大きいほうの暫定見積もりを使っています。`,
    budgetHarnessUncounted: (count: number, names: string) =>
      `質量が分からないハーネス（${count} 本、0 とはみなしていません。括弧内は足りない値）: ${names}`,
    budgetMode: (mode: string) => ` · モード ${mode}`,
    budgetMargin: (v: string) => `余裕 ${v}`,
    budgetLimit: (limit: string, margin: string) => `/ 上限 ${limit}（システムマージン ${margin}）`,
    limitFrom: (id: string) => `上限は要求 ${id} から（編集は要求で）`,
    budgetDry: "乾燥",
    budgetWet: "推薬込み",
    budgetTank: (id: string) => `タンク ${id}`,
    budgetTankMargin: (m: string) => `容積の余裕 ${m}`,
    budgetPropellant: "推薬",
    propellantNone: "推進系（マヌーバ・推進系の部品）が無いので、推薬は数えていません",
    propellantMissing: "推進系の入力が足りないので、推薬は数えていません",
    propellantFailed: (msg: string) => `推進系の解析が通らないので、推薬は数えていません: ${msg}`,
    unloadingUncounted: (tanks: string) =>
      `${tanks} に入る RCS アンロードの推薬を計算できず、数えていません。推薬込みの質量は未確認です（理由は propulsion.propellant。タンクの搭載量を書いても直せます）`,
    budgetOther: "（その他）",
    budgetOtherTitle: "系に属さず部品の配分も無い部品",
    budgetUncounted: (count: number, names: string) =>
      `値が無いので合計に数えていない部品（${count} 件、0 とはみなしていません）: ${names}`,
    note: (n: string) => `・${n}`,
  },
};

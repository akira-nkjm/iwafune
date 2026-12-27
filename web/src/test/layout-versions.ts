/**
 * 配置のアルゴリズムの版（features/diagram/layout/plan-key.ts の LAYOUT_VERSION）ごとの、結果の写し
 * （layout-cases.ts の入力を配置した結果の SHA-256。layout-identity.test.ts が照合する）。
 * 配置の結果が変わる変更をしたら、LAYOUT_VERSION を上げ、新しい版の行を足す（前の版の行は消さない）。
 */
export const LAYOUT_RESULT_DIGESTS: Record<number, string> = {
  1: "9850d640c59443e8ba185318a80f8ef89799f932bb02fa146bf628948ddf6e02",
  2: "5f73bbd65e207f6faf7757a10ec0df47096caf5435de83358f1cb0febb8bb93f",
  3: "01c7282f0d38d75e27c04bd105bb7fbef68a6e2411f0e3069135f521d5512c94",
  4: "78d6a25ea90c1a24f37a69cb621f96d7988cf7394cc8e8ed568c1a7573530572",
};

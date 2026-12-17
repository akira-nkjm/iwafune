/**
 * 起動 URL の `token` を消した検索部分。消すのはセッションを開けた（`ready`）あとだけ。
 * 通信の失敗（`offline`）などで開けなかったときに消すと、再読み込みでセッションを開き直せなくなるので残す。
 * 消すものが無い（token が無い・開けていない）ときは null。
 */
export function searchWithoutToken(search: string, status: string): string | null {
  if (status !== "ready") return null;
  const params = new URLSearchParams(search);
  if (!params.has("token")) return null;
  params.delete("token");
  return params.toString();
}

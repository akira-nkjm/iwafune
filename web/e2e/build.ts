import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const repo = fileURLToPath(new URL("../..", import.meta.url));
export const target = resolve(repo, process.env.CARGO_TARGET_DIR || "target-wt");

export default function build() {
  // CLI が配信する GUI を先にビルドする。
  execFileSync("pnpm", ["-C", "web", "build"], { cwd: repo, stdio: "inherit" });
  execFileSync("cargo", ["build", "--locked", "-p", "fune-cli"], {
    cwd: repo,
    env: { ...process.env, CARGO_TARGET_DIR: target },
    stdio: "inherit",
  });
}

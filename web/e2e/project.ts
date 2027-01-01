import { execFileSync, spawn } from "node:child_process";
import { mkdtemp, readdir, readFile, rm } from "node:fs/promises";
import { join, relative } from "node:path";
import { createInterface } from "node:readline";
import { target } from "./build";

const binary = join(target, "debug", process.platform === "win32" ? "fune.exe" : "fune");

export interface Project {
  dir: string;
  url: string;
  cli(...args: string[]): string;
}

export async function withProject(use: (project: Project) => Promise<void>) {
  const work = await mkdtemp(join(target, "gui-e2e-"));
  const dir = join(work, "demo");
  const cli = (...args: string[]) =>
    execFileSync(binary, ["--color", "never", "-C", dir, ...args], { encoding: "utf8" }).trim();
  try {
    execFileSync(binary, ["init", dir, "--demo"], { stdio: "pipe" });
    // ポート 0 で OS に割り当てを任せる。トークンも含め、CLI が表示する URL をそのまま開く。
    const gui = spawn(binary, ["--color", "never", "-C", dir, "gui", "--no-open", "--port", "0"], {
      stdio: ["ignore", "pipe", "pipe"],
    });
    let stderr = "";
    gui.stderr.setEncoding("utf8").on("data", (chunk: string) => {
      stderr += chunk;
    });
    const closed = new Promise<void>((done) => gui.once("close", () => done()));
    try {
      const url = await new Promise<string>((ready, fail) => {
        const lines = createInterface({ input: gui.stdout });
        const timeout = setTimeout(() => {
          lines.close();
          fail(new Error(`fune gui did not print a URL within 15 s\n${stderr}`));
        }, 15_000);
        void closed.then(() => {
          clearTimeout(timeout);
          fail(new Error(`fune gui exited before printing a URL (${gui.exitCode}): ${stderr}`));
        });
        gui.once("error", fail);
        lines.on("line", (line) => {
          const url = /Started the GUI: (\S+)\s*$/.exec(line)?.[1];
          if (url) {
            clearTimeout(timeout);
            ready(url);
          }
        });
      });
      await use({ dir, url, cli });
    } finally {
      const force = setTimeout(() => gui.kill("SIGKILL"), 3_000);
      gui.kill("SIGTERM");
      await closed;
      clearTimeout(force);
    }
  } finally {
    await rm(work, { recursive: true, force: true });
  }
}

/** 書き込みの途中だけある tmp と退避（`.<名前>.tmp`・`.<名前>.bak`）が、一覧と読み取りの間に消えたか */
function finishedWrite(name: string, error: unknown) {
  return /^\..+\.(tmp|bak)$/.test(name) && (error as NodeJS.ErrnoException).code === "ENOENT";
}

/**
 * 履歴とロックを置く作業用ディレクトリを除き、プロジェクトの全ファイルをバイト単位で読む。
 * 書き込みの途中にも呼べる。消えずに残った tmp と退避は結果に含める。
 */
export async function projectFiles(root: string) {
  const files = new Map<string, Buffer>();
  async function read(dir: string) {
    for (const entry of await readdir(dir, { withFileTypes: true })) {
      if (dir === root && entry.name === ".fune") continue;
      const path = join(dir, entry.name);
      if (entry.isDirectory()) await read(path);
      else if (entry.isFile()) {
        try {
          files.set(relative(root, path), await readFile(path));
        } catch (error) {
          if (!finishedWrite(entry.name, error)) throw error;
        }
      }
    }
  }
  await read(root);
  return files;
}

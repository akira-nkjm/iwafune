import { QueryClientProvider } from "@tanstack/react-query";
import { type ReactNode, useEffect } from "react";
import {
  isRouteErrorResponse,
  Links,
  Meta,
  Outlet,
  Scripts,
  ScrollRestoration,
  useLocation,
  useNavigate,
} from "react-router";
import { ApiError, openGuiSession } from "@/api/client";
import { queryClient } from "@/api/queries";
import { getT, useLang, useT } from "@/i18n";
import { SkeletonShell } from "@/kit/feedback/Loading";
import { themeBootScript } from "@/lib/theme";
import { searchWithoutToken } from "@/shell/session-url";
import { Toaster } from "@/ui/sonner";
import { TooltipProvider } from "@/ui/tooltip";
import type { Route } from "./+types/root";
import "@/styles/index.css";

export const meta: Route.MetaFunction = () => [{ title: "iwafune" }];

export const links: Route.LinksFunction = () => [
  { rel: "icon", type: "image/svg+xml", href: "/favicon.svg" },
];

/** ドキュメントの殻。SPA モードではビルド時にこれが index.html になる（fune-server が配信する） */
export function Layout({ children }: { children: ReactNode }) {
  const lang = useLang();
  return (
    // data-theme は themeBootScript と lib/theme.ts が付ける（React の管理の外）ので、ハイドレーションの食い違いは見ない
    <html lang={lang} suppressHydrationWarning>
      <head>
        <meta charSet="utf-8" />
        <meta name="referrer" content="no-referrer" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        {/* 最初の描画の前に配色の属性を付ける（明るい画面のちらつきを防ぐ） */}
        {/* biome-ignore lint/security/noDangerouslySetInnerHtml: 固定の文字列（色の値を持たない小さな script） */}
        <script dangerouslySetInnerHTML={{ __html: themeBootScript() }} />
        <Meta />
        <Links />
      </head>
      <body>
        <div id="root">{children}</div>
        <ScrollRestoration />
        <Scripts />
      </body>
    </html>
  );
}

/** ルートの描画や API の読み込みを始める前にセッションを確認する。 */
export async function clientLoader({ request }: Route.ClientLoaderArgs) {
  const token = new URL(request.url).searchParams.get("token");
  try {
    await openGuiSession(token);
    return { status: "ready" } as const;
  } catch (error) {
    return {
      status: error instanceof ApiError && error.status === 401 ? "unauthorized" : "offline",
    } as const;
  }
}

clientLoader.hydrate = true as const;

// 起動トークンの交換はページの初回読み込みで一度だけ行う。
export const shouldRevalidate = () => false;

export default function App({ loaderData }: Route.ComponentProps) {
  const lang = useLang();
  const t = useT();
  const location = useLocation();
  const navigate = useNavigate();
  useEffect(() => {
    // セッションを開けたときだけ token を URL から消す（開けなかったら残し、再読み込みで開き直せるようにする）
    const search = searchWithoutToken(location.search, loaderData.status);
    if (search === null) return;
    void navigate(
      { pathname: location.pathname, search, hash: location.hash },
      { replace: true, state: location.state },
    );
  }, [location, navigate, loaderData.status]);
  if (loaderData.status !== "ready") {
    const unauthorized = loaderData.status === "unauthorized";
    return (
      <main className="mx-auto max-w-lg p-8">
        <h1 className="font-semibold text-xl">
          {unauthorized ? t.shell.sessionRequired : t.shell.offline}
        </h1>
        {unauthorized && <p className="mt-2 text-ink-3 text-sm">{t.shell.sessionInstructions}</p>}
      </main>
    );
  }
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider delayDuration={200}>
        {/* 言語を切り替えたら画面を作り直す（getT() で引いた文字も新しい言語になる） */}
        <Outlet key={lang} />
        <Toaster
          position="bottom-right"
          closeButton
          toastOptions={{ classNames: { description: "whitespace-pre-line" } }}
        />
      </TooltipProvider>
    </QueryClientProvider>
  );
}

/**
 * 初回ロード中（SPA の index.html に焼き込まれる）。画面の枠（サイドバーと本体のパネル）の形のスケルトン。
 * 文言は `SkeletonShell` が `useT()` で引く（ハイドレーションの間は焼き込んだ日本語のまま。`getT()` だと英語のときに食い違う）
 */
export function HydrateFallback() {
  return <SkeletonShell />;
}

export function ErrorBoundary({ error }: Route.ErrorBoundaryProps) {
  const t = getT();
  let title = t.shell.errorTitle;
  let detail = t.shell.errorDetail;
  if (isRouteErrorResponse(error)) {
    title = error.status === 404 ? t.shell.pageNotFound : t.shell.statusError(error.status);
    detail = error.statusText || detail;
  } else if (error instanceof Error) {
    detail = error.message;
  }
  return (
    <main data-testid="route-error" className="mx-auto max-w-lg p-8">
      <h1 className="font-semibold text-xl">{title}</h1>
      <p className="mt-2 text-ink-3 text-sm">{detail}</p>
    </main>
  );
}

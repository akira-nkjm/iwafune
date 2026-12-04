import { lazy, Suspense } from "react";
import { useT } from "@/i18n";
import { Loading, SkeletonBlock } from "@/kit/feedback/Loading";
import { Working } from "@/kit/feedback/Working";
import type { SpaceViewProps } from "./SpaceView";

const Space = lazy(() => import("./SpaceView").then((m) => ({ default: m.SpaceView })));

/**
 * 軌道の 3D 図（場面と視点の操作）を遅れて読む。three.js を含む大きなチャンクなので、3D を出すまでは読まない（ビューワーのほかの部分と、ほかのページは読まない）。
 * 読む間は同じ大きさのスケルトンの上に、中央のロゴを出す。
 */
export function LazySpaceView(props: SpaceViewProps) {
  const t = useT();
  return (
    <Suspense
      fallback={
        <div className="relative h-full">
          <Loading className="h-full">
            <SkeletonBlock className="h-full min-h-[320px] rounded-card" />
          </Loading>
          <Working
            label={t.common.working.drawing3d}
            after={0}
            announce={false}
            className="absolute inset-0"
          />
        </div>
      }
    >
      <Space {...props} />
    </Suspense>
  );
}

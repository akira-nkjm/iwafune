import { type ReactNode, useEffect, useRef } from "react";
import { useViewRequests } from "@/kit/scene3d/SceneShell";
import { ViewControls3D } from "@/kit/scene3d/ViewControls3D";
import { ViewerScene, type ViewerSceneProps } from "./ViewerScene";

export type SpaceViewProps = Pick<
  ViewerSceneProps,
  | "layers"
  | "extent"
  | "sun"
  | "satellite"
  | "rings"
  | "fitRings"
  | "fit"
  | "marks"
  | "graticule"
  | "central"
  | "bodies"
  | "farBodies"
  | "sight"
  | "surface"
  | "coastline"
  | "axes"
> & {
  /** 合わせる相手の印。変わったら、全体が収まる視点へ戻す */
  fitKey: string;
  /** 図の右上の、視点の操作の帯の隣に置くもの */
  tools?: ReactNode;
};

/**
 * 軌道の 3D 図と、視点の操作（拡大・縮小・ホーム・視線まわりの回転）。three.js を含むので `LazySpaceView` が遅れて読む。
 * 視点の操作の依頼は、配置のページと同じ `useViewRequests`。
 */
export function SpaceView({ fitKey, tools, ...props }: SpaceViewProps) {
  const { home, zoom, zoomBy, roll, rollBy, goHome } = useViewRequests();
  const seen = useRef(fitKey);
  useEffect(() => {
    if (seen.current === fitKey) return;
    seen.current = fitKey;
    goHome();
  }, [fitKey, goHome]);
  return (
    <>
      <ViewerScene {...props} home={home} zoom={zoom} roll={roll} />
      <ViewControls3D onZoom={zoomBy} onRoll={rollBy} onHome={goHome} before={tools} axes />
    </>
  );
}

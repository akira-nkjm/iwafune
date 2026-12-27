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
  | "marks"
  | "graticule"
  | "central"
  | "bodies"
  | "farBodies"
  | "sight"
  | "surface"
  | "coastline"
>;

/**
 * 軌道の 3D 図と、視点の操作（拡大・縮小・ホーム・視線まわりの回転）。three.js を含むので `LazySpaceView` が遅れて読む。
 * 視点の操作の依頼は、配置のページと同じ `useViewRequests`。
 */
export function SpaceView(props: SpaceViewProps) {
  const { home, zoom, zoomBy, roll, rollBy, goHome } = useViewRequests();
  return (
    <>
      <ViewerScene {...props} home={home} zoom={zoom} roll={roll} />
      <ViewControls3D onZoom={zoomBy} onRoll={rollBy} onHome={goHome} />
    </>
  );
}

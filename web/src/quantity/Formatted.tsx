import { QuantityText } from "./QuantityText";
import { useFormatted } from "./use-formatted";

/** SI の値を、サーバーが選んだ単位と桁で出す。届くまでは fallback（同じ単位のまま値が変わったときは、新しい文字列が届くまで前の文字列）。suffix は dB のように数に添える文字 */
export function Formatted({
  si,
  dimension,
  unit = null,
  fallback,
  suffix = null,
}: {
  si: number;
  dimension: string;
  unit?: string | null;
  fallback: string;
  suffix?: string | null;
}) {
  const text = useFormatted(si, dimension, unit);
  return (
    <QuantityText>
      {text ?? fallback}
      {suffix ? ` ${suffix}` : ""}
    </QuantityText>
  );
}

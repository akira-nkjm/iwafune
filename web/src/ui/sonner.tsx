import {
  CircleCheckIcon,
  InfoIcon,
  Loader2Icon,
  OctagonXIcon,
  TriangleAlertIcon,
} from "lucide-react";
import type { CSSProperties } from "react";
import { Toaster as Sonner, type ToasterProps } from "sonner";
import { useT } from "@/i18n";
import { useScheme } from "@/lib/theme";

const Toaster = ({ toastOptions, ...props }: ToasterProps) => {
  // アプリの配色は <html data-theme> で、状態は lib/theme.ts の useScheme が持つ
  const theme = useScheme();
  const t = useT().common;

  return (
    <Sonner
      theme={theme}
      // 通知領域と閉じるボタンの読み上げ名（sonner の既定は英語）
      containerAriaLabel={t.notifications}
      className="toaster group"
      icons={{
        success: <CircleCheckIcon className="size-4" />,
        info: <InfoIcon className="size-4" />,
        warning: <TriangleAlertIcon className="size-4" />,
        error: <OctagonXIcon className="size-4" />,
        loading: <Loader2Icon className="size-4 animate-spin" />,
      }}
      // 色はこの画面のトークン（styles/index.css の --color-*）。shadcn の --popover などはここには無く、
      // 未定義のまま渡すと背景が透けて、下の図や凡例と重なって読めなくなる
      style={
        {
          "--normal-bg": "var(--color-popover)",
          "--normal-text": "var(--color-popover-foreground)",
          "--normal-border": "var(--color-line-strong)",
          "--border-radius": "var(--radius-card)",
        } as CSSProperties
      }
      {...props}
      // 呼び手の toastOptions は、既定の classNames（cn-toast）を置き換えずに足す
      toastOptions={{
        closeButtonAriaLabel: t.closeNotification,
        ...toastOptions,
        classNames: { toast: "cn-toast", ...toastOptions?.classNames },
      }}
    />
  );
};

export { Toaster };

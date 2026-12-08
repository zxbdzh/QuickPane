import { LoaderCircle, Pin, PinOff, Plus, Puzzle, SquareArrowOutUpRight, X } from "lucide-react";
import { useEffect, useState } from "react";

import { api } from "../api";
import type { AppSnapshot, BrowserExtension, PopupAnchor } from "../types";
import { cn } from "../lib/utils";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "./ui/alert-dialog";
import { Button } from "./ui/button";
import { Switch } from "./ui/switch";

/** 扩展管理页：安装/启停/卸载/固定未打包的 Chrome/Edge 扩展。 */
function ExtensionsPage({ run, onOpen, pinnedIds, popupSizes, popupWindowIds, onSetPopupWindow, applySnapshot }: {
  run: <T>(action: () => Promise<T>) => Promise<T | undefined>;
  onOpen: (extensionId: string, anchor: PopupAnchor) => void;
  pinnedIds: string[];
  popupSizes: Record<string, { width: number; height: number }>;
  popupWindowIds: string[];
  onSetPopupWindow: (extensionId: string, enabled: boolean) => Promise<void>;
  applySnapshot: (value: AppSnapshot) => void;
}) {
  const [extensions, setExtensions] = useState<BrowserExtension[] | null>(null);
  const [loadError, setLoadError] = useState(false);
  const [pendingAction, setPendingAction] = useState<string | null>(null);

  const load = () => {
    setLoadError(false);
    void run(api.listExtensions).then((items) => {
      if (items) setExtensions(items);
      else setLoadError(true);
    });
  };

  useEffect(() => {
    load();
    // 仅在进入页面时加载一次；后续操作直接用返回值刷新。
  }, [run]);

  const install = () => {
    if (pendingAction) return;
    setPendingAction("install");
    void run(api.installExtension).then((items) => {
      if (items) setExtensions(items);
    }).finally(() => setPendingAction(null));
  };

  return (
    <div className="mx-auto w-full px-6 pt-7 pb-16">
      <header className="flex items-end justify-between gap-4 pb-4">
        <div>
          <h1 className="text-lg font-semibold">扩展</h1>
          <p className="mt-0.5 text-xs text-muted-foreground">
            已内置油猴脚本管理器；也可添加 Chrome/Edge 扩展文件夹。
          </p>
        </div>
        <Button variant="ghost" size="sm" disabled={pendingAction !== null} className="text-primary hover:bg-soft hover:text-primary" onClick={install}>
          <Plus className="size-4" />添加扩展
        </Button>
      </header>
      <div className="mb-4 flex items-center justify-between border-b border-border pb-3 text-xs text-muted-foreground">
        <span>{extensions?.length ?? 0} 个扩展 · {extensions?.filter(item => item.enabled && item.loaded).length ?? 0} 个已加载</span>
        <Button variant="ghost" size="sm" disabled={pendingAction !== null} onClick={load}>重新检查</Button>
      </div>

      {extensions === null ? loadError ? (
        <div role="alert" className="grid place-items-center gap-3 rounded-lg border border-dashed border-destructive-border py-20 text-center">
          <p className="text-sm text-destructive">扩展列表加载失败</p>
          <Button variant="secondary" size="sm" onClick={load}>重试</Button>
        </div>
      ) : (
        <div className="grid place-items-center rounded-lg border border-dashed border-border py-20 text-sm text-muted-foreground" aria-live="polite">
          <LoaderCircle className="size-5 animate-spin" aria-hidden />
          <span className="sr-only">正在加载扩展</span>
        </div>
      ) : extensions.length === 0 ? (
        <div className="grid place-items-center gap-3 rounded-lg border border-dashed border-border py-20 text-center">
          <div className="grid size-12 place-items-center rounded-full bg-soft">
            <Puzzle className="size-5 text-on-soft" />
          </div>
          <div>
            <p className="text-sm font-medium">尚未安装扩展</p>
            <p className="mt-1 text-xs text-muted-foreground">
              选择一个包含 manifest.json 的文件夹即可完成安装。
            </p>
          </div>
          <Button variant="secondary" size="sm" disabled={pendingAction !== null} onClick={install}>
            <Plus className="size-4" />添加扩展
          </Button>
        </div>
      ) : (
        <div className="flex flex-col gap-2">
          {extensions.map((extension) => (
            <div
              className={cn(
                "flex flex-wrap items-center gap-3 rounded-lg border border-border bg-surface px-4 py-3",
                !extension.enabled && "opacity-50",
              )}
              key={extension.id}
            >
              {extension.icon ? (
                <img src={extension.icon} alt="" className="size-8 shrink-0 rounded-sm" />
              ) : (
                <div className="grid size-8 shrink-0 place-items-center rounded-sm bg-muted">
                  <Puzzle className="size-4 text-muted-foreground" />
                </div>
              )}
              <div className="min-w-0 flex-1">
                <p className="truncate text-sm font-medium">
                  {extension.builtin ? "暴力猴 · 油猴脚本" : extension.name}
                  {extension.builtin && <span className="ml-2 text-xs text-muted-foreground">内置</span>}
                  <span className="ml-2 text-xs text-muted-foreground">{extension.version}</span>
                </p>
                {extension.description ? (
                  <p className="truncate text-xs text-muted-foreground">{extension.builtin ? "安装和管理用户脚本，支持自动匹配网站、脚本启停与数据保存。" : extension.description}</p>
                ) : null}
                <p className={cn("mt-1 text-xs", extension.loadError ? "text-destructive" : "text-muted-foreground")} role={extension.loadError ? "alert" : undefined}>
                  {!extension.enabled ? "已停用" : extension.loadError ? `加载失败：${extension.loadError}` : extension.loaded ? "已加载" : "待加载"}
                </p>
              </div>
              {extension.popupUrl && extension.enabled && !extension.loadError ? (
                <Button
                  variant="ghost"
                  size="sm"
                  aria-label={`打开 ${extension.name} 面板`}
                  title={extension.builtin ? "打开油猴脚本管理" : "在小窗中打开扩展面板"}
                  className="shrink-0 text-primary hover:bg-soft hover:text-primary"
                  onClick={(event) => {
                    if (extension.builtin) {
                      void run(() => api.openExtensionOptions(extension.id)).then(next => { if (next) applySnapshot(next); });
                    } else {
                      const rect = event.currentTarget.getBoundingClientRect();
                      onOpen(extension.id, { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom });
                    }
                  }}
                >
                  <SquareArrowOutUpRight className="size-4" />{extension.builtin ? "管理脚本" : "打开面板"}
                </Button>
              ) : null}
              {extension.optionsUrl && extension.enabled && !extension.loadError && !extension.builtin && (
                <Button variant="ghost" size="sm" onClick={() => void run(() => api.openExtensionOptions(extension.id)).then(next => { if (next) applySnapshot(next); })}>
                  设置
                </Button>
              )}
              {extension.popupUrl && !extension.builtin && extension.enabled && !extension.loadError && (
                <div className="flex shrink-0 items-center gap-2">
                  <span className="text-xs text-muted-foreground">以普通窗口打开（下次打开生效）</span>
                  <Switch
                    checked={popupWindowIds.includes(extension.id)}
                    aria-label={`以普通窗口打开 ${extension.name}`}
                    disabled={pendingAction !== null}
                    onCheckedChange={(enabled) => {
                      setPendingAction(extension.id);
                      void onSetPopupWindow(extension.id, enabled).finally(() => setPendingAction(null));
                    }}
                  />
                </div>
              )}
              {popupSizes[extension.id] && (
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={pendingAction !== null}
                  onClick={() => {
                    setPendingAction(extension.id);
                    void run(() => api.resetExtensionPopupSize(extension.id)).then(next => {
                      if (next) applySnapshot(next);
                    }).finally(() => setPendingAction(null));
                  }}
                >
                  恢复自适应尺寸
                </Button>
              )}
              <Button
                variant="ghost"
                size="iconSm"
                aria-label={pinnedIds.includes(extension.id) ? `从导航栏取消固定 ${extension.name}` : `固定 ${extension.name} 到导航栏`}
                title={extension.popupUrl ? undefined : "该扩展没有面板，固定后点击无效果"}
                disabled={!extension.popupUrl}
                className={cn(
                  "shrink-0",
                  pinnedIds.includes(extension.id)
                    ? "text-primary hover:bg-soft hover:text-primary"
                    : "text-muted-foreground hover:bg-muted hover:text-foreground",
                )}
                onClick={() => {
                  const pinned = !pinnedIds.includes(extension.id);
                  void run(() => api.toggleExtensionPin(extension.id, pinned)).then((next) => {
                    if (next) applySnapshot(next);
                  });
                }}
              >
                {pinnedIds.includes(extension.id) ? <PinOff className="size-3.5" /> : <Pin className="size-3.5" />}
              </Button>
              <Switch
                checked={extension.enabled}
                aria-label={`启用或禁用 ${extension.name}`}
                disabled={pendingAction !== null}
                onCheckedChange={(enabled) => {
                  setPendingAction(extension.id);
                  void run(() => api.setExtensionEnabled(extension.id, enabled)).then((items) => {
                    if (items) setExtensions(items);
                  }).finally(() => setPendingAction(null));
                }}
              />
              <AlertDialog>
                <AlertDialogTrigger asChild>
                  <Button
                    variant="ghost"
                    size="iconSm"
                    aria-label={`卸载 ${extension.name}`}
                    disabled={pendingAction !== null}
                    className="text-muted-foreground hover:bg-destructive-soft hover:text-destructive"
                    onClick={(event) => { event.stopPropagation(); }}
                  >
                    <X className="size-3.5" />
                  </Button>
                </AlertDialogTrigger>
                <AlertDialogContent>
                  <AlertDialogTitle>卸载「{extension.name}」？</AlertDialogTitle>
                  <AlertDialogDescription>将移除该扩展及其本地文件，此操作不可撤销。</AlertDialogDescription>
                  <AlertDialogFooter>
                    <AlertDialogCancel>取消</AlertDialogCancel>
                    <AlertDialogAction
                      variant="destructive"
                      onClick={() => {
                        setPendingAction(extension.id);
                        void run(() => api.removeExtension(extension.id)).then((items) => {
                          if (items) setExtensions(items);
                        }).finally(() => setPendingAction(null));
                      }}
                    >
                      卸载
                    </AlertDialogAction>
                  </AlertDialogFooter>
                </AlertDialogContent>
              </AlertDialog>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export { ExtensionsPage };

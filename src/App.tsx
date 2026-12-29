import { LoaderCircle } from "lucide-react";
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import {
  type FormEvent,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { listen } from "@tauri-apps/api/event";

import { api } from "./api";
import type { AppSnapshot, ShellSection, TabRecord } from "./types";
import { pageFade, revealContent, revealRoot } from "./lib/motion";
import {
  getAddressSuggestions,
  getSourceSuggestions,
  type AddressSuggestion,
} from "./lib/address-suggestions";
import { parseSearchKeyword } from "./lib/quick-search";
import {
  browserShortcutFromKey,
  type ConfiguredBrowserShortcuts,
} from "./lib/browser-shortcuts";
import { TooltipProvider } from "./components/ui/tooltip";
import { TabStrip } from "./components/tab-strip";
import { CommandPalette } from "./components/command-palette";
import { NavigationBar } from "./components/navigation-bar";
import { NewTabPage } from "./components/new-tab-page";
import {
  BookmarksPage,
  DownloadsPage,
  HistoryPage,
} from "./components/data-page";
import { ExtensionsPage } from "./components/extensions-page";
import { SettingsPage } from "./components/settings-page";
import { LockScreen } from "./components/lock-screen";
import { ErrorBanner } from "./components/error-banner";
import { TabsManagerPage } from "./components/tabs-manager";

const EMPTY_SNAPSHOT: AppSnapshot = {
  data: {
    tabs: [],
    activeTabId: null,
    recentlyClosed: [],
    history: [],
    bookmarks: [],
    downloads: [],
    settings: {
      shortcut: null,
      paletteShortcut: "Ctrl+Shift+A",
      autostart: false,
      homeUrl: "https://kaodes.com",
      searchTemplate: "https://cn.bing.com/search?q={query}",
      historyDays: 90,
      passwordHash: null,
      lockOnSystemLock: true,
      autoLockAfterHideSeconds: 0,
      quickLinks: [],
      proxyMode: "system",
      proxyUrl: "",
      pinnedExtensions: [],
      extensionPopupSizes: {},
      extensionPopupWindows: [],
      tabHibernationMinutes: 15,
    },
    workspaces: [],
    activeWorkspaceId: null,
    sessionSnapshots: [],
  },
  locked: false,
  firstRun: true,
  hasPassword: false,
  windowVisible: true,
  windowAlwaysOnTop: false,
  pinnedExtensions: [],
  recoveryMessage: null,
};

function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot>(EMPTY_SNAPSHOT);
  const [section, setSection] = useState<ShellSection>("newtab");
  const [ready, setReady] = useState(false);
  const [address, setAddress] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [zoom, setZoom] = useState(1);
  const [windowTopPending, setWindowTopPending] = useState(false);
  const [navOverlayOpen, setNavOverlayOpen] = useState(false);
  const [tabStripOverlayOpen, setTabStripOverlayOpen] = useState(false);
  const [paletteRequest, setPaletteRequest] = useState<{
    mode: "all" | "closed";
    serial: number;
  } | null>(null);
  const overlayOpen = navOverlayOpen || tabStripOverlayOpen;
  const addressRef = useRef<HTMLInputElement>(null);
  const lastActiveUrl = useRef<string | null>(null);
  const syncedAddress = useRef("");

  const activeTab = useMemo(
    () =>
      snapshot.data.tabs.find((tab) => tab.id === snapshot.data.activeTabId) ??
      null,
    [snapshot.data.activeTabId, snapshot.data.tabs],
  );
  const locked = snapshot.locked || snapshot.firstRun;
  const browsing = useMemo(
    () =>
      !locked &&
      section === "newtab" &&
      activeTab != null &&
      activeTab.url !== "quickpane://newtab",
    [activeTab, locked, section],
  );
  const addressKeyword = useMemo(() => parseSearchKeyword(address), [address]);
  const addressSuggestions = useMemo(
    () =>
      addressKeyword.source
        ? getSourceSuggestions({
            source: addressKeyword.source,
            query: addressKeyword.term,
            tabs: snapshot.data.tabs,
            bookmarks: snapshot.data.bookmarks,
            history: snapshot.data.history,
            limit: 20,
          })
        : getAddressSuggestions({
            query: address,
            quickLinks: snapshot.data.settings.quickLinks,
            bookmarks: snapshot.data.bookmarks,
            history: snapshot.data.history,
            tabs: snapshot.data.tabs,
          }),
    [
      address,
      addressKeyword.source,
      addressKeyword.term,
      snapshot.data.bookmarks,
      snapshot.data.history,
      snapshot.data.settings.quickLinks,
      snapshot.data.tabs,
    ],
  );
  const otherWorkspaces = useMemo(
    () =>
      snapshot.data.workspaces.filter(
        (workspace) => workspace.id !== snapshot.data.activeWorkspaceId,
      ),
    [snapshot.data.activeWorkspaceId, snapshot.data.workspaces],
  );

  const applySnapshot = useCallback((next: AppSnapshot) => {
    setSnapshot(next);
    setError(next.recoveryMessage ?? null);
    const active = next.data.tabs.find(
      (tab) => tab.id === next.data.activeTabId,
    );
    const activeUrl = active?.url ?? null;
    setSection((current) => {
      if (next.locked) return "lock";
      if (current === "lock" && !next.firstRun) return "newtab";
      if (
        (activeUrl === "quickpane://newtab" || activeUrl?.startsWith("chrome-extension://")) &&
        lastActiveUrl.current !== activeUrl
      ) {
        return "newtab";
      }
      return current;
    });
    lastActiveUrl.current = activeUrl;
  }, []);

  const run = useCallback(
    async <T,>(action: () => Promise<T>): Promise<T | undefined> => {
      try {
        setError(null);
        return await action();
      } catch (reason) {
        const message =
          reason instanceof Error ? reason.message : String(reason);
        setError(message);
        return undefined;
      }
    },
    [],
  );

  // main WebView 扩缩：浏览态收缩到 chrome（网页区域无遮挡、鼠标直达网页）；
  // 浮层/非浏览页/锁屏扩回满幅。收缩延迟一拍，等浮层退场动画播完再缩窗。
  useEffect(() => {
    const expanded = locked || !browsing || overlayOpen || Boolean(error);
    if (!expanded) {
      const timer = window.setTimeout(
        () => void run(() => api.setShellExpanded(false)),
        120,
      );
      return () => window.clearTimeout(timer);
    }
    void run(() => api.setShellExpanded(true));
  }, [browsing, error, locked, overlayOpen, run]);

  const runSnapshot = useCallback(
    async (action: () => Promise<AppSnapshot>) => {
      const next = await run(action);
      if (next) applySnapshot(next);
      return next;
    },
    [applySnapshot, run],
  );

  const switchWorkspace = useCallback(
    async (workspaceId: string) => {
      const next = await runSnapshot(() => api.switchWorkspace(workspaceId));
      if (next) setSection("newtab");
    },
    [runSnapshot],
  );

  const restoreSessionSnapshot = useCallback(
    async (snapshotId: string, asNewWorkspace: boolean) => {
      const next = await runSnapshot(() =>
        api.restoreSessionSnapshot(snapshotId, asNewWorkspace),
      );
      // 成功后展示恢复的页面；失败时保留原有管理页和错误提示。
      if (next) setSection("newtab");
    },
    [runSnapshot],
  );

  const toggleWindowTop = async () => {
    if (windowTopPending) return;
    setWindowTopPending(true);
    try {
      await runSnapshot(() => api.setWindowAlwaysOnTop(!snapshot.windowAlwaysOnTop));
    } finally {
      setWindowTopPending(false);
    }
  };

  useEffect(() => {
    void api
      .snapshot()
      .then((next) => {
        applySnapshot(next);
        setReady(true);
        if (next.locked) setSection("lock");
        else if (next.firstRun) setSection("lock");
        else {
          const active = next.data.tabs.find(
            (tab) => tab.id === next.data.activeTabId,
          );
          setSection(
            active?.url === "quickpane://newtab" ? "newtab" : "newtab",
          );
          if (active?.url && active.url !== "quickpane://newtab") {
            void api
              .selectTab(active.id)
              .then(applySnapshot)
              .catch((reason) => setError(setErrorFromUnknown(reason)));
          }
        }
      })
      .catch((reason) => {
        setError(setErrorFromUnknown(reason));
        setReady(true);
      });

    const cleanups = Promise.all([
      listen<AppSnapshot>("app-snapshot", (event) =>
        applySnapshot(event.payload),
      ),
      listen<string>("open-section", (event) => {
        const next = event.payload as ShellSection;
        setSection(next);
        void api.showShell(true);
      }),
      listen<string>("shortcut-error", (event) => setError(event.payload)),
      listen("focus-address", () => {
        window.requestAnimationFrame(() => {
          if (document.querySelector('[role="dialog"], [role="alertdialog"]'))
            return;
          addressRef.current?.focus();
          addressRef.current?.select();
        });
      }),
    ]);
    return () => {
      void cleanups.then((items) => items.forEach((cleanup) => cleanup()));
    };
  }, [applySnapshot]);

  useEffect(() => {
    const next =
      activeTab?.url === "quickpane://newtab" ? "" : (activeTab?.url ?? "");
    // 点击网页不会让壳层 input 失焦，不能用 focus 判断；只有用户改过地址才跳过。
    const editing =
      document.activeElement === addressRef.current &&
      address !== syncedAddress.current;
    if (editing) return;
    syncedAddress.current = next;
    if (address !== next) setAddress(next);
  }, [activeTab?.id, activeTab?.url, address]);

  const openSection = useCallback(
    (next: ShellSection) => {
      setSection(next);
      void runSnapshot(() => api.showShell(true));
    },
    [runSnapshot],
  );

  const openTabMenu = useCallback(
    (tabId: string, event: React.MouseEvent) => {
      event.preventDefault();
      void run(() =>
        api.showTabMenuWindow(tabId, event.clientX, event.clientY),
      );
    },
    [run],
  );

  const selectTab = useCallback(
    (tab: TabRecord) => {
      setSection(tab.url === "quickpane://newtab" ? "newtab" : "newtab");
      void runSnapshot(() => api.selectTab(tab.id));
    },
    [runSnapshot],
  );

  const selectTabById = useCallback(
    (tabId: string) => {
      const tab = snapshot.data.tabs.find((item) => item.id === tabId);
      if (tab) selectTab(tab);
    },
    [selectTab, snapshot.data.tabs],
  );

  const cycleTab = useCallback(
    (direction: 1 | -1) => {
      if (snapshot.data.tabs.length < 2) return;
      const currentIndex = snapshot.data.tabs.findIndex(
        (tab) => tab.id === snapshot.data.activeTabId,
      );
      const baseIndex = currentIndex >= 0 ? currentIndex : 0;
      const nextIndex =
        (baseIndex + direction + snapshot.data.tabs.length) %
        snapshot.data.tabs.length;
      const next = snapshot.data.tabs[nextIndex];
      if (next) selectTab(next);
    },
    [selectTab, snapshot.data.activeTabId, snapshot.data.tabs],
  );

  const createTab = useCallback(
    (url?: string) => {
      setSection("newtab");
      void runSnapshot(() =>
        activeTab?.url === "quickpane://newtab" && url
          ? api.navigate(activeTab.id, url)
          : api.newTab(url, true),
      );
    },
    [activeTab, runSnapshot],
  );

  const navigateActiveTab = useCallback(
    (input: string) => {
      if (!activeTab || !input.trim()) return;
      setAddress(input);
      setSection("newtab");
      void runSnapshot(() => api.navigate(activeTab.id, input));
    },
    [activeTab, runSnapshot],
  );

  const selectSuggestion = useCallback(
    (suggestion: AddressSuggestion) => {
      if (suggestion.tabId) {
        const tab = snapshot.data.tabs.find(
          (item) => item.id === suggestion.tabId,
        );
        if (tab) {
          selectTab(tab);
          return;
        }
      }
      navigateActiveTab(suggestion.url);
    },
    [navigateActiveTab, selectTab, snapshot.data.tabs],
  );

  const submitAddress = useCallback(
    (event?: FormEvent) => {
      event?.preventDefault();
      navigateActiveTab(address);
    },
    [address, navigateActiveTab],
  );

  const handleShortcut = useCallback(
    (shortcut: string, event?: globalThis.KeyboardEvent) => {
      if (event?.defaultPrevented || snapshot.locked || snapshot.firstRun)
        return;
      switch (shortcut) {
        case "escape":
          event?.preventDefault();
          void run(api.hide);
          break;
        case "next-tab":
        case "previous-tab":
          event?.preventDefault();
          cycleTab(shortcut === "previous-tab" ? -1 : 1);
          break;
        case "restore-tab":
          if (!snapshot.data.recentlyClosed.length) return;
          event?.preventDefault();
          void runSnapshot(() => api.restoreClosedTab());
          break;
        case "quick-switch":
          event?.preventDefault();
          setPaletteRequest({ mode: "all", serial: Date.now() });
          break;

        case "new-tab":
          event?.preventDefault();
          createTab();
          break;
        case "focus-address":
          event?.preventDefault();
          addressRef.current?.focus();
          addressRef.current?.select();
          break;
        case "close-tab":
          if (!activeTab) return;
          event?.preventDefault();
          void runSnapshot(() => api.removeTab(activeTab.id));
          break;
        case "history":
        case "downloads":
          event?.preventDefault();
          openSection(shortcut);
          break;
        case "bookmark":
          if (!activeTab?.url.startsWith("http")) return;
          event?.preventDefault();
          void runSnapshot(() =>
            api.addBookmark(activeTab.title, activeTab.url),
          );
          break;
        case "find":
          event?.preventDefault();
          void run(api.find);
          break;
        case "zoom-in": {
          event?.preventDefault();
          const next = Math.min(5, zoom + 0.1);
          setZoom(next);
          void run(() => api.zoom(next));
          break;
        }
        case "zoom-out": {
          event?.preventDefault();
          const next = Math.max(0.25, zoom - 0.1);
          setZoom(next);
          void run(() => api.zoom(next));
          break;
        }
        case "zoom-reset":
          event?.preventDefault();
          setZoom(1);
          void run(() => api.zoom(1));
          break;
      }
    },
    [
      activeTab,
      applySnapshot,
      createTab,
      cycleTab,
      openSection,
      run,
      snapshot.data.recentlyClosed.length,
      snapshot.firstRun,
      snapshot.locked,
      zoom,
    ],
  );

  useEffect(() => {
    const handler = (event: globalThis.KeyboardEvent) => {
      const shortcut = browserShortcutFromKey(event, {
        palette: snapshot.data.settings.paletteShortcut,
      } satisfies ConfiguredBrowserShortcuts);
      if (shortcut) handleShortcut(shortcut, event);
    };
    window.addEventListener("keydown", handler);
    const cleanup = listen<string>("browser-shortcut", (event) =>
      handleShortcut(event.payload),
    );
    return () => {
      window.removeEventListener("keydown", handler);
      void cleanup.then((dispose) => dispose());
    };
  }, [handleShortcut, snapshot.data.settings.paletteShortcut]);

  if (!ready) {
    return (
      <div className="flex h-full items-center justify-center gap-3 bg-background text-sm text-muted-foreground">
        <LoaderCircle className="size-4 animate-spin" />
        正在打开 QuickPane
      </div>
    );
  }

  return (
    <MotionConfig reducedMotion="user">
      <TooltipProvider>
        <motion.main
          initial={false}
          variants={revealRoot}
          animate={snapshot.windowVisible ? "visible" : "hidden"}
          className={`flex h-full flex-col ${browsing ? "bg-transparent" : "bg-surface"}`}
        >
          {locked ? null : (
            <>
              <TabStrip
                tabs={snapshot.data.tabs}
                activeId={snapshot.data.activeTabId}
                workspaces={snapshot.data.workspaces}
                activeWorkspaceId={snapshot.data.activeWorkspaceId}
                onSelect={selectTab}
                onContextMenu={openTabMenu}
                onClose={(id) => void runSnapshot(() => api.removeTab(id))}
                onNew={() => createTab()}
                onOpenPalette={(mode) =>
                  setPaletteRequest({ mode, serial: Date.now() })
                }
                onCreateWorkspace={(name) =>
                  void runSnapshot(() => api.createWorkspace(name))
                }
                onRenameWorkspace={(workspaceId, name) =>
                  void runSnapshot(() => api.renameWorkspace(workspaceId, name))
                }
                onRemoveWorkspace={(workspaceId) =>
                  void runSnapshot(() => api.removeWorkspace(workspaceId))
                }
                onSwitchWorkspace={(workspaceId) =>
                  void switchWorkspace(workspaceId)
                }
                onSaveSnapshot={(name) =>
                  void runSnapshot(() => api.saveSessionSnapshot(name))
                }
                onOverlayOpenChange={setTabStripOverlayOpen}
              />
              <CommandPalette
                request={paletteRequest}
                tabs={snapshot.data.tabs}
                recentlyClosed={snapshot.data.recentlyClosed}
                workspaces={otherWorkspaces}
                sessionSnapshots={snapshot.data.sessionSnapshots ?? []}
                bookmarks={snapshot.data.bookmarks}
                history={snapshot.data.history}
                activeTabId={snapshot.data.activeTabId}
                onSelectTab={selectTabById}
                onRestoreClosed={(id) =>
                  void runSnapshot(() => api.restoreClosedTab(id))
                }
                onSwitchWorkspace={(workspaceId) =>
                  void switchWorkspace(workspaceId)
                }
                onRestoreSnapshot={(snapshotId) =>
                  void restoreSessionSnapshot(snapshotId, false)
                }
                onOpenUrl={(url) => createTab(url)}
                onOpenChange={setTabStripOverlayOpen}
              />
              <NavigationBar
                activeTab={activeTab}
                address={address}
                onAddress={setAddress}
                onSubmit={submitAddress}
                addressRef={addressRef}
                suggestions={addressSuggestions}
                onSuggestion={selectSuggestion}
                keywordSource={addressKeyword.source}
                workspaces={otherWorkspaces}
                onOpenUrl={(url) => createTab(url)}
                onCloseTab={(id) => void runSnapshot(() => api.removeTab(id))}
                onMoveTabToWorkspace={(tabId, workspaceId) =>
                  void runSnapshot(() =>
                    api.moveTabToWorkspace(tabId, workspaceId),
                  )
                }
                onOverlayOpenChange={setNavOverlayOpen}
                windowVisible={snapshot.windowVisible}
                windowAlwaysOnTop={snapshot.windowAlwaysOnTop}
                windowTopPending={windowTopPending}
                onToggleWindowTop={() => void toggleWindowTop()}
                bookmarked={Boolean(
                  activeTab &&
                    snapshot.data.bookmarks.some(
                      (item) => item.url === activeTab.url,
                    ),
                )}
                onBookmark={() => {
                  if (!activeTab?.url.startsWith("http")) return;
                  void runSnapshot(() =>
                    api.addBookmark(activeTab.title, activeTab.url),
                  );
                }}
                onBack={() => void run(api.back)}
                onForward={() => void run(api.forward)}
                onReload={() => void run(api.reload)}
                onHome={() => createTab(snapshot.data.settings.homeUrl)}
                onHide={() => void run(api.hide)}
                pinnedExtensions={snapshot.pinnedExtensions ?? []}
                onExtensionClick={(extension, anchor) => {
                  if (!extension.popupUrl) return;
                  void run(() =>
                    api.showExtensionPopup(extension.id, anchor),
                  );
                }}
                hasPassword={snapshot.hasPassword}
                onOpenSection={openSection}
                onLockNow={() => void run(api.lockNow)}
              />
            </>
          )}

          <motion.section
            initial={false}
            variants={revealContent}
            animate={snapshot.windowVisible ? "visible" : "hidden"}
            className={`min-h-0 flex-1 ${locked || browsing ? "overflow-hidden" : "overflow-y-auto"}`}
          >
            <AnimatePresence mode="wait" initial={false}>
              {locked ? (
                <motion.div
                  key="lock"
                  className="h-full"
                  variants={pageFade}
                  initial="initial"
                  animate="animate"
                  exit="exit"
                >
                  <LockScreen
                    snapshot={snapshot}
                    applySnapshot={applySnapshot}
                    run={run}
                  />
                </motion.div>
              ) : browsing ? null : (
                <motion.div
                  key={section}
                  className="min-h-full"
                  variants={pageFade}
                  initial="initial"
                  animate="animate"
                  exit="exit"
                >
                  {section === "newtab" &&
                  activeTab?.url === "quickpane://newtab" ? (
                    <NewTabPage
                      snapshot={snapshot}
                      onNavigate={(url) =>
                        void runSnapshot(() => api.navigate(activeTab.id, url))
                      }
                      onSection={openSection}
                      onUpdateQuickLinks={(quickLinks) =>
                        void runSnapshot(() =>
                          api.updateSettings({
                            ...snapshot.data.settings,
                            quickLinks,
                          }),
                        )
                      }
                    />
                  ) : section === "history" ? (
                    <HistoryPage
                      snapshot={snapshot}
                      onOpen={createTab}
                      onClear={() => void runSnapshot(() => api.clearHistory())}
                    />
                  ) : section === "bookmarks" ? (
                    <BookmarksPage
                      snapshot={snapshot}
                      onOpen={createTab}
                      onRemove={(id) =>
                        void runSnapshot(() => api.removeBookmark(id))
                      }
                    />
                  ) : section === "downloads" ? (
                    <DownloadsPage
                      snapshot={snapshot}
                      onOpen={(path) => void run(() => api.openDownload(path))}
                      onClear={() =>
                        void runSnapshot(() => api.clearDownloads())
                      }
                    />
                  ) : section === "extensions" ? (
                    <ExtensionsPage
                      run={run}
                      applySnapshot={applySnapshot}
                      pinnedIds={snapshot.data.settings.pinnedExtensions ?? []}
                      popupSizes={snapshot.data.settings.extensionPopupSizes ?? {}}
                      popupWindowIds={snapshot.data.settings.extensionPopupWindows ?? []}
                      onSetPopupWindow={async (extensionId, enabled) => {
                        const next = await run(() => api.setExtensionPopupWindow(extensionId, enabled));
                        if (next) applySnapshot(next);
                      }}
                      onOpen={(extensionId, anchor) =>
                        void run(() => api.showExtensionPopup(extensionId, anchor))
                      }
                    />
                  ) : section === "tabs" ? (
                    <TabsManagerPage
                      snapshot={snapshot}
                      workspaces={otherWorkspaces}
                      onBatch={(action, tabIds, workspaceId) =>
                        void runSnapshot(() =>
                          api.applyTabBatch(action, tabIds, workspaceId),
                        )
                      }
                      onSelectTab={selectTabById}
                      onSaveSnapshot={(name) =>
                        void runSnapshot(() => api.saveSessionSnapshot(name))
                      }
                      onRestoreSnapshot={(snapshotId, asNewWorkspace) =>
                        void restoreSessionSnapshot(snapshotId, asNewWorkspace)
                      }
                      onDeleteSnapshot={(snapshotId) =>
                        void runSnapshot(() =>
                          api.deleteSessionSnapshot(snapshotId),
                        )
                      }
                    />
                  ) : section === "settings" ? (
                    <SettingsPage
                      snapshot={snapshot}
                      applySnapshot={applySnapshot}
                      run={run}
                    />
                  ) : null}
                </motion.div>
              )}
            </AnimatePresence>
          </motion.section>

          <ErrorBanner error={error} onDismiss={() => setError(null)} />
        </motion.main>
      </TooltipProvider>
    </MotionConfig>
  );
}

function setErrorFromUnknown(reason: unknown) {
  return reason instanceof Error ? reason.message : String(reason);
}

export default App;

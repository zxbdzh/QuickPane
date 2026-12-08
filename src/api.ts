import { invoke } from "@tauri-apps/api/core";
import type {
  AppSnapshot,
  BrowserExtension,
  PopupAnchor,
  ProxyMode,
  QuickLink,
} from "./types";

export type UpdateInfo = {
  version: string;
  notes: string | null;
  pubDate: string | null;
};

export type UpdateProgress = {
  downloaded: number;
  total: number | null;
};

export type TabBatchAction = "close" | "bookmark" | "mute" | "unmute" | "move";

export const api = {
  snapshot: () => invoke<AppSnapshot>("get_snapshot"),
  newTab: (url?: string, activate = true) =>
    invoke<AppSnapshot>("new_tab", { url: url ?? null, activate }),
  selectTab: (tabId: string) => invoke<AppSnapshot>("select_tab", { tabId }),
  removeTab: (tabId: string) => invoke<AppSnapshot>("remove_tab", { tabId }),
  setTabPinned: (tabId: string, pinned: boolean) =>
    invoke<AppSnapshot>("set_tab_pinned", { tabId, pinned }),
  setTabMuted: (tabId: string, muted: boolean) =>
    invoke<AppSnapshot>("set_tab_muted", { tabId, muted }),
  restoreClosedTab: (tabId?: string) =>
    invoke<AppSnapshot>("restore_closed_tab", { tabId: tabId ?? null }),
  createWorkspace: (name: string) =>
    invoke<AppSnapshot>("create_workspace", { name }),
  renameWorkspace: (workspaceId: string, name: string) =>
    invoke<AppSnapshot>("rename_workspace", { workspaceId, name }),
  removeWorkspace: (workspaceId: string) =>
    invoke<AppSnapshot>("remove_workspace", { workspaceId }),
  switchWorkspace: (workspaceId: string) =>
    invoke<AppSnapshot>("switch_workspace", { workspaceId }),
  moveTabToWorkspace: (tabId: string, workspaceId: string) =>
    invoke<AppSnapshot>("move_tab_to_workspace", { tabId, workspaceId }),
  applyTabBatch: (
    action: TabBatchAction,
    tabIds: string[],
    workspaceId?: string,
  ) =>
    invoke<AppSnapshot>("apply_tab_batch", {
      update: { action, tabIds, workspaceId: workspaceId ?? null },
    }),
  saveSessionSnapshot: (name: string) =>
    invoke<AppSnapshot>("save_session_snapshot", { name }),
  deleteSessionSnapshot: (snapshotId: string) =>
    invoke<AppSnapshot>("delete_session_snapshot", { snapshotId }),
  renameSessionSnapshot: (snapshotId: string, name: string) =>
    invoke<AppSnapshot>("rename_session_snapshot", { snapshotId, name }),
  restoreSessionSnapshot: (snapshotId: string, asNewWorkspace: boolean) =>
    invoke<AppSnapshot>("restore_session_snapshot", {
      snapshotId,
      asNewWorkspace,
    }),
  navigate: (tabId: string, input: string) =>
    invoke<AppSnapshot>("navigate", { tabId, input }),
  reload: () => invoke<void>("reload"),
  back: () => invoke<void>("go_back"),
  forward: () => invoke<void>("go_forward"),
  find: () => invoke<void>("find_in_page"),
  zoom: (scale: number) => invoke<void>("zoom_page", { scale }),
  showShell: (visible: boolean) =>
    invoke<AppSnapshot>("show_shell", { visible }),
  setWindowAlwaysOnTop: (enabled: boolean) =>
    invoke<AppSnapshot>("set_window_always_on_top", { enabled }),
  hide: () => invoke<void>("hide_to_tray"),
  exit: () => invoke<void>("exit_app"),
  setShortcut: (shortcut: string) =>
    invoke<AppSnapshot>("set_global_shortcut", { shortcut }),
  updateSettings: (update: {
    shortcut: string | null;
    paletteShortcut: string;
    autostart: boolean;
    homeUrl: string;
    searchTemplate: string;
    historyDays: number;
    lockOnSystemLock: boolean;
    autoLockAfterHideSeconds: number;
    quickLinks: QuickLink[];
    proxyMode: ProxyMode;
    proxyUrl: string;
    tabHibernationMinutes: number;
  }) => invoke<AppSnapshot>("update_settings", { update }),
  addBookmark: (title: string, url: string) =>
    invoke<AppSnapshot>("add_bookmark", { title, url }),
  removeBookmark: (bookmarkId: string) =>
    invoke<AppSnapshot>("remove_bookmark", { bookmarkId }),
  clearHistory: () => invoke<AppSnapshot>("clear_history"),
  clearDownloads: () => invoke<AppSnapshot>("clear_downloads"),
  openDownload: (path: string) => invoke<void>("open_download", { path }),
  clearSiteData: () => invoke<void>("clear_site_data"),
  setPassword: (newPassword: string, currentPassword?: string) =>
    invoke<AppSnapshot>("set_app_password", {
      newPassword,
      currentPassword: currentPassword ?? null,
    }),
  disablePassword: (currentPassword: string) =>
    invoke<AppSnapshot>("disable_app_password", { currentPassword }),
  unlock: (password: string) => invoke<AppSnapshot>("unlock_app", { password }),
  skipPasswordSetup: () => invoke<AppSnapshot>("skip_password_setup"),
  lockNow: () => invoke<void>("lock_now"),
  listExtensions: () => invoke<BrowserExtension[]>("list_extensions"),
  installExtension: () => invoke<BrowserExtension[]>("install_extension"),
  removeExtension: (extensionId: string) =>
    invoke<BrowserExtension[]>("remove_extension", { extensionId }),
  setExtensionEnabled: (extensionId: string, enabled: boolean) =>
    invoke<BrowserExtension[]>("set_extension_enabled", {
      extensionId,
      enabled,
    }),
  setExtensionPopupWindow: (extensionId: string, enabled: boolean) =>
    invoke<AppSnapshot>("set_extension_popup_window", { extensionId, enabled }),
  showTabMenuWindow: (tabId: string, x: number, y: number) =>
    invoke<void>("show_tab_menu_window", { tabId, x, y }),
  setShellExpanded: (expanded: boolean) =>
    invoke<void>("set_shell_expanded", { expanded }),
  showExtensionPopup: (extensionId: string, anchor: PopupAnchor) =>
    invoke<void>("show_extension_popup", { extensionId, anchor }),
  openExtensionOptions: (extensionId: string) =>
    invoke<AppSnapshot>("open_extension_options", { extensionId }),
  resetExtensionPopupSize: (extensionId: string) =>
    invoke<AppSnapshot>("reset_extension_popup_size", { extensionId }),
  toggleExtensionPin: (extensionId: string, pinned: boolean) =>
    invoke<AppSnapshot>("toggle_extension_pin", { extensionId, pinned }),
  checkUpdate: () => invoke<UpdateInfo | null>("check_update"),
  installUpdate: () => invoke<void>("install_update"),
};

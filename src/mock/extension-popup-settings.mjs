export function updatePopupWindows(current, extensionId, enabled) {
  return enabled
    ? current.includes(extensionId) ? current : [...current, extensionId]
    : current.filter((id) => id !== extensionId);
}

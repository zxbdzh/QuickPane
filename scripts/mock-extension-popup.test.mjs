import assert from "node:assert/strict";
import test from "node:test";

import { updatePopupWindows } from "../src/mock/extension-popup-settings.mjs";

test("extension window mode is idempotent and clears only the selected extension", () => {
  const initial = ["existing-extension"];
  const enabled = updatePopupWindows(initial, "mock-cookie-cleaner", true);
  assert.deepEqual(enabled, ["existing-extension", "mock-cookie-cleaner"]);
  assert.deepEqual(updatePopupWindows(enabled, "mock-cookie-cleaner", true), enabled);
  assert.deepEqual(updatePopupWindows(enabled, "mock-cookie-cleaner", false), initial);
  assert.deepEqual(updatePopupWindows(enabled, "existing-extension", false), ["mock-cookie-cleaner"]);
  assert.deepEqual(initial, ["existing-extension"]);
});

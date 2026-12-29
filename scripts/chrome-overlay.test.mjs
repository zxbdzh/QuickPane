import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const nav = await readFile(
  new URL("../src/components/navigation-bar.tsx", import.meta.url),
  "utf8",
);

test("导航栏本身建立堆叠层，汉堡菜单才能盖住浏览内容区", () => {
  assert.match(
    nav,
    /<nav className="relative z-40 flex h-\[54px\]/,
    "浏览态内容区在导航栏之后绘制；没有 z-index 时菜单会画在网页下面",
  );
});

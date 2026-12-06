(() => {
  // 只给当前扩展主文档装窄消息桥，不暴露 Tauri invoke，也不把 iframe 当成面板。
  if (window.top !== window) return;
  const current = new URL(location.href);
  const expected = new URL(__POPUP_URL__);
  current.hash = expected.hash = '';
  if (current.href !== expected.href) return;
  const tabs = window.chrome?.tabs;
  if (typeof tabs?.query === 'function') {
    const query = tabs.query;
    tabs.query = function (options, ...args) {
      // WebView2 把面板当作独立窗口；仍由原生查询处理权限和其它筛选，避免误选历史网页。
      if (options?.active === true && options.currentWindow === true
          && options.windowId === undefined && options.lastFocusedWindow !== false) {
        const { currentWindow, ...filters } = options;
        options = { ...filters, lastFocusedWindow: true };
      }
      return query.call(tabs, options, ...args);
    };
  }
  let previous = '';
  let scheduled = false;
  function measure() {
    scheduled = false;
    const body = document.body;
    if (!body) return;
    // 根节点 scrollHeight 至少等于视口；用内容范围测量，避免只长不缩的反馈。
    const range = document.createRange();
    range.selectNodeContents(body);
    const rect = range.getBoundingClientRect();
    const box = body.getBoundingClientRect();
    const css = getComputedStyle(body);
    // body 的滚动尺寸包含溢出内容，又不会像根节点那样至少等于视口宽度（宽视口下
    // 根节点会把尺寸锁在视口值，面板永远缩不回扩展的真实宽度）。
    // 末尾留 2px：测量值取整后若恰好等于视口，内容会差一点点又触发滚动条，
    // 滚动条再占掉宽度，横向纵向互相挤成两条。
    const width = Math.ceil(Math.max(rect.right, box.right, body.scrollWidth) + window.scrollX + (parseFloat(css.marginRight) || 0)) + 2;
    const height = Math.ceil(Math.max(rect.bottom, box.bottom, body.scrollHeight) + window.scrollY + (parseFloat(css.marginBottom) || 0)) + 2;
    const value = JSON.stringify({ kind: 'size', width, height });
    if (value !== previous) { previous = value; window.chrome.webview.postMessage(value); }
  }
  function schedule() {
    if (!scheduled) { scheduled = true; requestAnimationFrame(measure); }
  }
  function ready() {
    const style = document.createElement('style');
    // 扩展常禁用根滚动；受工作区限制时必须仍可到达全部内容。
    // 不覆盖 html 宽度：fit-content 对中文取最小可断行宽度，会把弹窗压成窄缝；
    // 保留扩展自己的宽度，未设时用初始视口宽度（400px）自然折行。
    style.textContent = 'html { overflow: auto !important; } body { overflow: visible !important; min-height: 0 !important; }';
    document.documentElement.append(style);
    const resize = new ResizeObserver(schedule);
    let observedBody;
    function followBody() {
      if (observedBody !== document.body) {
        if (observedBody) resize.unobserve(observedBody);
        observedBody = document.body;
        if (observedBody) resize.observe(observedBody);
      }
      schedule();
    }
    // 观察文档才能收到 body 替换；尺寸监听只保留当前节点。
    new MutationObserver(followBody).observe(document, { childList: true, subtree: true, attributes: true, characterData: true });
    window.addEventListener('resize', schedule);
    document.addEventListener('load', schedule, true);
    followBody();
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', ready, { once: true });
  else ready();
})();

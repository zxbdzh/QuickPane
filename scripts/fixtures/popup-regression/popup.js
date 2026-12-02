// 第二次及以后打开时同步阻塞 3 秒，把 load 事件推迟，给「加载中取消」留出操作窗口。
// 首次打开保持快速，避免影响其它回归项。同步脚本位于 body 末尾，仍在 load 之前执行。
const opens = Number(localStorage.getItem('qp-opens') || 0) + 1;
localStorage.setItem('qp-opens', String(opens));
if (opens > 1) {
  const slowUntil = Date.now() + 3000;
  while (Date.now() < slowUntil) { /* 故意阻塞主线程 */ }
}

const result = document.querySelector('#result');
for (const button of document.querySelectorAll('button[data-size]')) {
  button.onclick = () => { document.body.dataset.size = button.dataset.size; };
}

// 只调用浏览器原生 API；文本结果区区分取消、空输入和真实输入。
document.querySelector('#alert').onclick = () => {
  alert('离线回归：原生 alert');
  result.textContent = 'alert：已继续';
};
document.querySelector('#confirm').onclick = () => {
  result.textContent = `confirm：${confirm('离线回归：原生 confirm')}`;
};
document.querySelector('#prompt').onclick = () => {
  result.textContent = `prompt：${JSON.stringify(prompt('离线回归：原生 prompt', '示例'))}`;
};

// 整体替换 body：验证尺寸测量会重新观察新 body，而不是停留在旧节点上。
document.querySelector('#replace').onclick = () => {
  const next = document.createElement('body');
  next.innerHTML = '<p>body 已替换（宽 640，内容高 300）</p>'
    + '<div style="height:300px;background:#ffd9b3">替换后的内容区</div>';
  next.style.width = '640px';
  document.documentElement.replaceChild(next, document.body);
};

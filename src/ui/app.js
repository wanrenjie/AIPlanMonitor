'use strict';
const $ = (id) => document.getElementById(id);
const all = (selector) => document.querySelectorAll(selector);
const icons = {
  help: 'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0 M9 9a3 3 0 1 1 4.5 2.6Q12 12.4 12 14 M12 17h.01',
  pin: 'M15 4l5 5-3 1-4 5 1 4-9-9 4 1 5-4z M9 15l-6 6',
  moon: 'M20.5 14A9 9 0 0 1 10 3.5 9 9 0 1 0 20.5 14Z',
  sun: 'M16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0 M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5',
  settings:
    'M9 5l1-3h4l1 3 2 1 3-.3 2 3.5-2 2.2v2l2 2.1-2 3.5-3-.5-2 1-1 2.5h-4l-1-2.5-2-1-3 .5-2-3.5 2-2.1v-2L2 9.2l2-3.5L7 6z M15.3 12a3.3 3.3 0 1 1-6.6 0 3.3 3.3 0 1 1 6.6 0',
  refresh: 'M20 10a8.3 8.3 0 0 0-14-4L3 9m0-5v5h5m-4 5a8.3 8.3 0 0 0 14 4l3-3m0 5v-5h-5',
  info: 'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M12 16v-5h-1M12 7.5h.01',
  search: 'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0 M15 15l6 6',
  close: 'M6 6l12 12M6 18L18 6',
  plus: 'M12 5v14M5 12h14',
  upload: 'M4 16v4h16v-4M12 15V3m-5 5 5-5 5 5',
  right: 'M9 6l6 6-6 6',
  external: 'M14 4h6v6m0-6-10 10m0-9H5a1 1 0 0 0-1 1v13a1 1 0 0 0 1 1h13a1 1 0 0 0 1-1v-5',
  box: 'M12 2 3 7v10l9 5 9-5V7z M3 7l9 5 9-5M12 12v10M7.5 4.5l9 5',
  layers: 'M12 3 2 8l10 5 10-5zM2 12l10 5 10-5M2 16l10 5 10-5',
};
const icon = (name) =>
  `<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="${icons[name]}"/></svg>`;
all('[data-icon]').forEach((b) => {
  if (b.title) b.setAttribute('aria-label', b.title);
  b.insertAdjacentHTML('afterbegin', icon(b.dataset.icon));
});
const esc = (s) =>
  String(s ?? '').replace(
    /[&<>"']/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c],
  );
const fmt = (n) => Number(n || 0).toLocaleString('en-US');
const compact = (n) =>
  Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 2 }).format(n);
const shortDate = (d) => d.slice(5).replace('-', '/');
const send = (type, payload = {}) => window.ipc.postMessage(JSON.stringify({ type, ...payload }));
const line = (label, value) => `<div class="line"><span>${esc(label)}</span><b>${esc(value)}</b></div>`;
const total = (r) => r.input_tokens + r.output_tokens;
const names = {
  zcode: 'ZCode',
  opencode: 'OpenCode',
  antigravity: 'Antigravity',
  'grok-build': 'Grok Build',
  'deepseek-desktop': 'DeepSeek 桌面端',
  'claude-local': 'Claude Code',
  'codex-local': 'Codex',
  'cursor-dashboard': 'Cursor',
  manual: '手动登记',
  import: '文件导入',
  codex: 'Codex',
  glm: 'GLM Coding Plan',
  gemini: 'Gemini · Antigravity',
  claude: 'Claude Code',
  cursor: 'Cursor 明细',
  grok: 'X Super · Grok',
  anthropic: 'Claude API',
  openai: 'OpenAI API',
  openrouter: 'OpenRouter',
  deepseek: 'DeepSeek',
};
const colors = ['#746af1', '#16b79c', '#f29b42', '#4c99ea', '#db6c9f'];
let prefs = { days: 7, dark: false, pinned: true, showOverview: true },
  data,
  tab = 'model',
  syncing = false;
let filter = {},
  scrollToTable = false,
  serial = 0,
  timer,
  searchTimer,
  totals;
function toast(text) {
  $('toast').textContent = text;
  $('toast').hidden = false;
  clearTimeout(timer);
  timer = setTimeout(() => ($('toast').hidden = true), 3200);
}
function applyPrefs() {
  document.documentElement.classList.toggle('dark', prefs.dark);
  $('pin').setAttribute('aria-pressed', prefs.pinned);
  $('pin').title = prefs.pinned ? '取消窗口置顶' : '窗口置顶';
  $('pin').setAttribute('aria-label', $('pin').title);
  $('theme').innerHTML = icon(prefs.dark ? 'sun' : 'moon');
  $('theme').title = prefs.dark ? '切换到浅色模式' : '切换到深色模式';
  $('theme').setAttribute('aria-label', $('theme').title);
  all('[data-days]').forEach((b) => b.setAttribute('aria-pressed', +b.dataset.days === prefs.days));
  const showOverview = !window.AIPM_MACOS || prefs.showOverview !== false;
  const heading = document.querySelector('.heading');
  const overview = document.querySelector('.overview');
  if (heading) heading.hidden = !showOverview;
  if (overview) overview.hidden = !showOverview;
  const overviewToggle = $('showOverview');
  if (overviewToggle) overviewToggle.checked = prefs.showOverview !== false;
}
function changePref(key, value) {
  prefs[key] = value;
  applyPrefs();
  send('preferences', { prefs });
}
$('theme').onclick = () => changePref('dark', !prefs.dark);
if (window.AIPM_MACOS && $('overviewSetting')) {
  $('overviewSetting').hidden = false;
  $('showOverview').onchange = () => changePref('showOverview', $('showOverview').checked);
}
$('pin').onclick = () => changePref('pinned', !prefs.pinned);
$('sync').onclick = () => {
  $('sync').disabled = true;
  send('sync');
};
all('[data-days]').forEach(
  (b) =>
    (b.onclick = () => {
      if (prefs.days === +b.dataset.days) return;
      clearFilters();
      changePref('days', +b.dataset.days);
    }),
);
let waitingForGrok = false, grokAuto = false, grokRetry = false, grokLinking = false, grokBrowser = false;
function accountLinks(detail = false) {
  const label = grokLinking ? '返回 Grok 窗口' : grokRetry ? '检查 X 同步' : grokAuto ? 'X 自动刷新 · 15 分钟' : '开启 X 自动刷新';
  const action = grokAuto && !grokRetry && !grokLinking && !detail ? 'manage' : 'link';
  return '<span class="accountLinks">' +
    '<button type="button" class="soft" data-x-action="' + action + '">' + (detail && grokAuto ? '查看 Grok 页面' : label) + '</button>' +
    (detail && grokAuto ? '<button type="button" data-x-action="off">关闭自动刷新</button>' : '') +
    (detail && grokBrowser && !grokAuto ? '<button type="button" data-grok ' + (waitingForGrok ? 'disabled' : '') + '>浏览器单次更新 ' + icon('external') + '</button>' : '') +
    '</span>';
}
document.addEventListener('click', (event) => {
  const action = event.target.closest('[data-x-action]')?.dataset.xAction;
  if (action === 'manage') editQuota('x-super');
  if (action === 'link' || action === 'off') {
    if ($('modal').open) $('modal').close();
    send(action === 'link' ? 'linkGrok' : 'disableGrok');
  }
  if (event.target.closest('[data-deepseek]')) openDialog('settings', true);
  if (event.target.closest('button[data-grok]')) send('connectGrok');
});
function renderStatus() {
  $('sync').disabled = syncing;
  $('sync').classList.toggle('busy', syncing);
  const failed = data.last_sync.filter((s) => s.status === 'error');
  const last = data.last_sync.filter((s) => s.status === 'ok').at(-1)?.finished_at;
  const label = last ? `上次同步 ${last.slice(11, 16)}` : '暂无同步数据';
  const problem = failed.length === 1 ? `${names[failed[0].source]} 同步失败` : `${failed.length} 个来源异常`;
  $('status').className = syncing ? 'working' : failed.length ? 'warn' : last ? '' : 'idle';
  $('status').innerHTML =
    esc(syncing ? '正在同步用量…' : label + (failed.length ? '  ·  ' + problem : '')) + icon('right');
  $('sources').innerHTML =
    data.last_sync
      .map((s) => {
        const hint = s.message.includes('HTTP 401')
          ? s.source === 'cursor'
            ? '请在 Cursor 客户端重新登录以获取明细。X Super 周额度独立同步。'
            : '验证失败（401），请检查密钥。'
          : s.message;
        return `<div class="sourceBlock"><div class="source">${esc(names[s.source] || s.source)}<span class="${esc(s.status)}">${esc(s.finished_at?.slice(11, 16))} · ${{ ok: '成功', error: '失败', skipped: '已跳过' }[s.status]}</span></div><p>${esc(hint)}</p>${s.source === 'grok' ? accountLinks() : ''}</div>`;
      })
      .join('') || '<p>首次同步后将在这里显示各来源状态。</p>';
  renderBalances();
}
function metric(id, value) {
  $(id).textContent = fmt(value).length > (innerWidth < 470 ? 10 : 12) ? compact(value) : fmt(value);
  $(id).title = fmt(value);
}
function renderOverview() {
  const sum = (k) => data.by_day.reduce((n, d) => n + d[k], 0);
  totals = {
    input: sum('input_tokens'),
    output: sum('output_tokens'),
    requests: sum('requests'),
    total: sum('total_tokens'),
  };
  const today = data.by_day.find((d) => d.day === data.today)?.total_tokens || 0;
  metric('total', totals.total);
  $('secondLabel').textContent = data.days === 1 ? '平均每次请求' : '今日用量';
  metric('second', data.days === 1 ? Math.round(totals.total / (totals.requests || 1)) : today);
  metric('requests', totals.requests);
  for (const [id, n] of [
    ['in', totals.input],
    ['out', totals.output],
  ]) {
    $(id).textContent = fmt(n);
  }
  $('counts').innerHTML =
    '<p>总用量为输入加输出。缓存读取和写入单列，推理用量不重复计入。仅统计已同步或手动登记的记录。</p>' +
    line('统计日期', data.since + ' — ' + data.today) +
    line('输入', fmt(totals.input)) +
    line('输出', fmt(totals.output)) +
    line('合计', fmt(totals.total)) +
    line('缓存读取', fmt(sum('cache_read_tokens'))) +
    line('缓存写入', fmt(sum('cache_write_tokens'))) +
    line('推理', fmt(sum('reasoning_tokens'))) +
    '<p>本地记录按模型归类，来源页可查看各客户端。订阅余额和百分比不折算为 Token。Grok Build 按轮次结束时间统计，Cursor 账期累计值按账期日期归入图表。</p>';
  $('coverage').innerHTML = data.by_source.map(r =>
    `<button title="查看${esc(names[r.source] || r.source)}明细 · 最近记录 ${esc(r.last_day)}">${esc(names[r.source] || r.source)} <b>${compact(r.total_tokens)}</b></button>`
  ).join('');
  all('#coverage button').forEach((el, i) => {
    const source = data.by_source[i].source;
    el.onclick = () => drill({source}, names[source] || source);
  });
  drawChart();
}
function drawChart() {
  const hourly = data.days === 1;
  const history = data.days === 0;
  const months = new Map();
  if (history) for (const r of data.by_day) {
    const month = r.day.slice(0, 7);
    if (!months.has(month)) months.set(month, {
      label: month.slice(2).replace('-', '/'), where: {month}, input: 0, output: 0, value: 0
    });
    const bucket = months.get(month);
    bucket.input += r.input_tokens;
    bucket.output += r.output_tokens;
    bucket.value += r.total_tokens;
  }
  const n = history ? months.size : hourly ? 24 : data.days;
  const buckets = history ? Array.from(months.values()) : Array.from({ length: n }, (_, i) => {
    const day = new Date(Date.parse(data.since) + i * 86400000).toISOString().slice(0, 10);
    const hour = String(i).padStart(2, '0');
    const row = hourly ? data.hours.find((h) => h.hour === hour) : data.by_day.find((d) => d.day === day);
    return {
      label: hourly ? hour + ':00' : shortDate(day),
      where: hourly ? { hour } : { day },
      input: row?.input_tokens || 0,
      output: row?.output_tokens || 0,
      value: row?.total_tokens || 0,
    };
  });
  const peak = Math.max(...buckets.map((b) => b.value), 4);
  const unit = 10 ** Math.floor(Math.log10(peak / 4));
  const step = peak < 20 ? Math.ceil(peak / 4) : (Math.ceil((peak / 4 / unit) * 4) * unit) / 4;
  const top = step * 4;
  $('trend').textContent = history ? '每月用量' : hourly ? '每小时用量' : '每日用量';
  const ticks = [0, 1, 2, 3, 4]
    .map((i) => `<div class="grid" style="bottom:${i * 25}%"><span>${compact(i * step)}</span></div>`)
    .join('');
  const bars = buckets
    .map((b, i) => {
      const interval = history ? Math.ceil(n / (innerWidth < 500 ? 5 : 10)) : innerWidth < 500 ? 6 : hourly ? 4 : 5;
      const label = history ? i % interval === 0 : n === 7 || i === n - 1 || (i % interval === 0 && i < n - (innerWidth < 500 ? 5 : 3));
      return `<button class="bar" aria-label="${b.label} 用量 ${b.value}，查看明细"><span class="stack" style="height:${(b.value / top) * 100}%;min-height:${b.value ? 3 : 0}px"><i style="height:${(b.output / (b.value || 1)) * 100}%"></i></span>${label ? '<small>' + b.label + '</small>' : ''}</button>`;
    })
    .join('');
  const tip = $('tip');
  tip.hidden = true;
  $('chart').innerHTML = ticks + `<div class="bars ${n > 7 ? 'dense' : ''}">${bars}</div>`;
  all('.bar').forEach((el, i) => {
    const b = buckets[i];
    el.onmousemove = () => {
      tip.innerHTML = `<b>${b.label}</b> · ${fmt(b.value)}<br>输入　${fmt(b.input)}<br>输出　${fmt(b.output)}`;
      const box = el.getBoundingClientRect();
      tip.style.top = Math.max(6, box.top - 82) + 'px';
      tip.style.left = Math.max(6, Math.min(innerWidth - 180, box.x + box.width / 2 - 86)) + 'px';
      tip.hidden = false;
    };
    el.onfocus = () => {
      if (el.matches(':focus-visible')) el.onmousemove();
    };
    el.onmouseleave = el.onblur = () => (tip.hidden = true);
    el.onclick = () => drill(b.where, b.label);
  });
}
document.querySelector('main').onscroll = () => ($('tip').hidden = true);
function clearFilters() {
  clearTimeout(searchTimer);
  filter = {};
  scrollToTable = false;
  $('query').value = '';
  $('query').hidden = false;
  $('filters').hidden = true;
  $('filters').querySelector('span')?.remove();
}
function setTab(name) {
  clearFilters();
  tab = name;
  all('[data-tab]').forEach((b) => b.setAttribute('aria-pressed', b.dataset.tab === name));
}
function drill(where, text) {
  $('tip').hidden = true;
  setTab('events');
  filter = where;
  scrollToTable = true;
  $('filters').hidden = false;
  $('query').hidden = true;
  const label = document.createElement('span');
  label.textContent = '筛选 · ' + text;
  $('filters').prepend(label);
  renderTable();
}
all('[data-tab]').forEach(
  (b) =>
    (b.onclick = () => {
      setTab(b.dataset.tab);
      scrollToTable = tab === 'events';
      renderTable();
      if (tab === 'plan') document.querySelector('.toolbar').scrollIntoView({ block: 'start' });
    }),
);
$('clear').onclick = () => {
  clearFilters();
  renderTable();
};
$('search').onclick = () => {
  const show = $('filters').hidden || $('query').hidden;
  clearFilters();
  renderTable();
  if (show) {
    $('filters').hidden = false;
    $('query').focus();
  }
};
$('query').oninput = () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => {
    filter.page = 0;
    renderTable();
  }, 125);
};
const empty = (text) => `<div class="empty">${text}</div>`;
function renderTable() {
  if (!data) return;
  const rows = $('rows');
  const search = $('query').value.trim().toLowerCase();
  const bySource = tab === 'source';
  rows.className = bySource ? 'model' : tab;
  if (tab === 'events') {
    send('events', { filter: { ...filter, search }, serial: ++serial });
    return;
  }
  if (tab === 'plan') return renderPlanRows(search);
  const list = bySource
    ? data.by_source.map(r => ({...r, model:names[r.source] || r.source, plan_name:'最近记录 ' + r.last_day}))
      .filter(r => r.model.toLowerCase().includes(search))
    : data.by_model.filter((r) => [r.model, r.plan_name].join(' ').toLowerCase().includes(search));
  const head = `<div class="row columns"><span>${bySource ? '记录来源' : '模型名称'}</span><span>输入</span><span>输出</span><span>合计</span><span class="shareTitle">占比</span></div>`;
  rows.innerHTML =
    head +
    (list.length
      ? list
          .map((r, i) => {
            const name = r.model || '未标注模型';
            const percent = totals.total ? (100 * r.total_tokens) / totals.total : 0;
            const percentLabel = percent > 0 && percent < 0.1 ? '&lt;0.1' : +percent.toFixed(1);
            return `<button class="row item" style="--c:${colors[i % colors.length]}" title="${esc(r.plan_name)} · ${esc(name)} · 查看明细">
      <span class="name"><span class="glyph">${icon('box')}</span><b>${esc(name)}</b></span>
      <span>${fmt(r.input_tokens)}</span><span>${fmt(r.output_tokens)}</span><b>${fmt(r.total_tokens)}</b>
      <span class="share"><span class="track"><i style="width:${percent}%"></i></span><span>${percentLabel}%</span></span></button>`;
          })
          .join('')
      : empty(search ? '没有匹配的记录' : '这段时间还没有用量记录'));
  all('.item').forEach(
    (el, i) =>
      (el.onclick = () => {
        const r = list[i];
        if (bySource) return drill({source:r.source}, r.model);
        drill({ model: r.model, plan: r.plan_id }, (r.model || '未标注模型') + ' · ' + r.plan_name);
      }),
  );
}
function renderEvents(events) {
  const { items, page, count, size } = events;
  filter.page = page;
  const pages = Math.ceil(count / size);
  const head =
    '<div class="row columns"><span>时间</span><span style="text-align:left">模型 / 套餐</span><span>输入</span><span>输出</span><span>合计</span></div>';
  const pager = `<div class="pager"><button id="prev" ${page === 0 ? 'disabled' : ''}>上一页</button><span>${fmt(count)} 条 · ${page + 1} / ${pages}</span><button id="next" ${page + 1 >= pages ? 'disabled' : ''}>下一页</button></div>`;
  $('rows').innerHTML =
    head +
    (count
      ? pager +
        items
          .map(
            (r) => `<button class="row event">
    <span>${esc(shortDate(r.day))} <small>${esc(r.occurred_at.slice(11, 16))}</small></span>
    <span class="truncate" style="text-align:left"><b class="truncate">${esc(r.model || '未标注模型')}</b><small>${esc(r.plan_name)}</small></span>
    <span>${fmt(r.input_tokens)}</span><span>${fmt(r.output_tokens)}</span><b>${fmt(total(r))}</b></button>`,
          )
          .join('')
      : empty('没有匹配的记录'));
  if (scrollToTable) document.querySelector('.toolbar').scrollIntoView({ block: 'start' });
  scrollToTable = false;
  if (!count) return;
  $('prev').onclick = () => {
    filter.page = page - 1;
    renderTable();
  };
  $('next').onclick = () => {
    filter.page = page + 1;
    renderTable();
  };
  all('.event').forEach(
    (el, i) =>
      (el.onclick = () => {
        const r = items[i];
        $('detail').innerHTML =
          line('套餐', r.plan_name) +
          line('模型', r.model || '未标注') +
          line('时间', r.occurred_at.slice(0, 19).replace('T', ' ')) +
          line('来源', names[r.source] || r.source) +
          line('输入 / 输出', fmt(r.input_tokens) + ' / ' + fmt(r.output_tokens)) +
          line('合计', fmt(total(r))) +
          line('缓存读取 / 写入', fmt(r.cache_read_tokens) + ' / ' + fmt(r.cache_write_tokens)) +
          line('推理', fmt(r.reasoning_tokens)) +
          line('请求次数', fmt(r.requests)) +
          (r.cost_usd != null ? line('费用 · USD', r.cost_usd) : '') +
          (r.note ? line('备注', r.note) : '');
        openDialog('detail');
      }),
  );
}
function openDialog(name, deepseekOnly = false) {
  $('problem').hidden = true;
  all('.body>section').forEach((s) => (s.hidden = s.id !== name));
  $('title').textContent = {
    guide: '使用说明 / User guide',
    settings: '接口设置',
    entry: '记一笔',
    batch: '批量导入',
    detail: '用量明细',
    sources: '同步详情',
    counts: 'Token 统计口径',
  }[name];
  if (name === 'settings') {
    $('keys').reset();
    all('#keys input').forEach((input) => {
      const hide = deepseekOnly && input.name !== 'deepseek';
      input.disabled = hide;
      input.closest('label').hidden = hide;
    });
    $('deepseekKey').required = deepseekOnly;
    $('manualDeepSeek').hidden = !deepseekOnly;
    $('keys').querySelector('[data-open="sources"]').hidden = deepseekOnly;
    $('keysHelp').textContent = deepseekOnly
      ? '输入 DeepSeek 开放平台密钥，保存后立即查询 API 余额。密钥由 Windows 加密保存在本机。'
      : '新密钥由 Windows 加密保存在本机，留空保留原值。';
    if (deepseekOnly) $('title').textContent = 'DeepSeek · API 余额';
    $('saveKeys').textContent = deepseekOnly ? '保存并查询余额' : '保存密钥';
    fillForms();
  }
  if (!$('modal').open) $('modal').showModal();
  $('modal').scrollTop = 0;
  if (deepseekOnly) $('deepseekKey').focus();
}
all('[data-open]').forEach((b) => (b.onclick = () => openDialog(b.dataset.open)));
all('[data-guide]').forEach(b => {
  b.onclick = () => {
    all('[data-guide]').forEach(t => t.setAttribute('aria-pressed', t === b));
    all('#guide article').forEach(a => a.hidden = a.id !== 'guide-' + b.dataset.guide);
  };
});
$('legal').ontoggle = () => {
  if ($('legal').open && !$('licenseText').textContent) send('licenses');
};
$('close').onclick = () => $('modal').close();
$('manualDeepSeek').onclick = () => {
  $('keys').reset();
  editQuota('deepseek');
};
$('modal').onclose = () => $('keys').reset();
all('form').forEach(
  (form) =>
    (form.onsubmit = (e) => {
      e.preventDefault();
      const values = Object.fromEntries(new FormData(form));
      form.querySelector('.primary').disabled = true;
      if (form.id === 'quota')
        send('quota', { plan: form.dataset.plan, quota: { unit: values.unit, amount: +values.amount } });
      if (form.id === 'manual') send('manual', { ...values, input: +values.input, output: +values.output });
      if (form.id === 'keys') send('keys', { keys: values });
      if (form.id === 'import') send('import', values);
    }),
);
function fillForms() {
  const plan = $('plans').value || 'deepseek';
  $('plans').replaceChildren(
    ...data.plans.map((p) => new Option(p.name, p.id, p.id === plan, p.id === plan)),
  );
  $('planIds').innerHTML = data.plans.map((p) => line(p.name, p.id)).join('');
  all('#keys input').forEach(
    (input) => (input.placeholder = data.keys[input.name]
      ? (input.required ? '已保存 · 输入新密钥即可替换' : '已保存 · 留空保留')
      : input.name === 'deepseek' ? '粘贴 sk-… 密钥' : '未设置'),
  );
}
window.receive = (msg) => {
  if (msg.licenses) {
    $('licenseText').textContent = msg.licenses;
    return;
  }
  if (msg.waitingForGrok != null) waitingForGrok = msg.waitingForGrok;
  if (msg.waitingForGrok && !msg.data) {
    if ($('modal').open) $('modal').close();
    renderStatus();
    toast('请保持 Grok 概览页打开，登录后会自动读取周额度。');
    return;
  }
  if (msg.browserError) {
    if (!$('modal').open) return toast(msg.browserError);
    $('problem').textContent=msg.browserError;
    $('problem').hidden=false;
    return;
  }
  if (msg.events) {
    if (tab === 'events' && serial === msg.serial) renderEvents(msg.events);
    return;
  }
  syncing = msg.syncing;
  if (msg.saved || msg.error) all('form .primary').forEach((el) => (el.disabled = false));
  if (msg.error) {
    $('sync').disabled = syncing;
    if ($('modal').open) {
      $('problem').textContent = msg.error;
      $('problem').hidden = false;
    } else {
      toast(msg.error);
      $('status').textContent = '读取失败 · 请重试';
    }
    return;
  }
  prefs = msg.prefs;
  grokAuto = msg.grokAuto;
  grokBrowser = msg.grokBrowser;
  grokRetry = msg.grokRetry;
  grokLinking = msg.grokLinking;
  data = msg.data;
  applyPrefs();
  if (msg.saved) {
    $(msg.saved).reset();
    $('modal').close();
    if (msg.saved === 'import' || msg.saved === 'manual') {
      setTab('events');
      scrollToTable = true;
    }
  }
  if (msg.message && (!msg.message.includes('同步失败') || !data.last_sync.some((s) => s.status === 'error')))
    toast(msg.message);
  fillForms();
  renderStatus();
  renderOverview();
  renderTable();
};
window.onresize = () => {
  if (data) renderOverview();
};
$('unit').onchange = quotaInput;
$('removeQuota').onclick = () => send('quota', { plan: $('quota').dataset.plan, quota: null });
setInterval(() => {
  if (data) {
    renderBalances();
    if (tab === 'plan') renderTable();
  }
}, 60000);
send('ready');

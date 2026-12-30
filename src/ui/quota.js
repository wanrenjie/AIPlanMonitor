'use strict';
const providers = {
  chatgpt: 'codex',
  gemini: 'gemini',
  glm: 'glm',
  'x-super': 'grok',
  deepseek: 'deepseek',
  openrouter: 'openrouter',
};
const remainingText = (n) => Number(n.toFixed(2)) + '%';
const dateTimeHK = (value) => {
  if (!value) return '';
  const ts =
    typeof value === 'number' || /^\d+$/.test(value)
      ? Number(value) * (Number(value) < 1e11 ? 1000 : 1)
      : Date.parse(value);
  const date = new Date(ts + 8 * 3600000);
  if (!Number.isFinite(date.getTime())) return '';
  return date.toISOString().slice(5, 16).replace('-', '/').replace('T', ' ');
};
function windowName(minutes) {
  if (minutes === 10080) return '每周';
  if (minutes % 1440 === 0) return minutes / 1440 + ' 天';
  if (minutes % 60 === 0) return minutes / 60 + ' 小时';
  return minutes + ' 分钟';
}
function quotasFor(plan) {
  const key = providers[plan.id];
  const latest = data.last_sync.find((s) => s.source === key);
  const snap = data.snapshots[key];
  const custom = data.snapshots['quota:' + plan.id];
  const rows = [];
  const source = {
    codex: snap?.source === 'account' ? 'Codex 账号' : 'Codex 日志',
    gemini: 'Antigravity',
    glm: '智谱接口',
    grok: 'Grok 控制台',
    deepseek: 'DeepSeek 接口',
    openrouter: 'OpenRouter 接口',
  }[key];
  const observed = snap?.observed || snap?.synced_at || snap?.updated_at;
  const stale = latest?.status !== 'ok' || Date.now() - Date.parse(observed) > 86400000 ||
    (key === 'codex' && (snap?.cached || snap?.source !== 'account' ||
      dateTimeHK(observed).slice(0, 5) !== dateTimeHK(Date.now()).slice(0, 5)));
  const addWindow = (label, remaining, reset, extra) => {
    const when = dateTimeHK(reset);
    const expired = when && Number(reset) * (Number(reset) < 1e11 ? 1000 : 1) <= Date.now();
    rows.push({
      label,
      percent: expired ? null : remaining,
      value: expired ? '待更新' : remainingText(remaining),
      extra,
      when,
      expired,
      stale,
      source,
      observed,
    });
  };
  for (const w of snap?.windows || []) {
    addWindow(
      w.label || windowName(w.minutes),
      w.remaining,
      w.reset,
      w.calls != null ? fmt(w.calls) + ' / ' + fmt(w.cap) + ' 次' : '',
    );
  }
  if (key === 'grok') {
    if (Number.isFinite(snap?.remaining) && snap.reset_day) {
      // Hide the previous day's cache, but accept readings from the reset day itself.
      const resetStart = Date.parse(snap.reset_day + 'T00:00:00Z');
      const now = Date.now();
      const expired = !Number.isFinite(resetStart) || now >= resetStart + 86400000 ||
        (now >= resetStart && !(Date.parse(observed) >= resetStart));
      rows.push({
        label: '本周',
        percent: expired ? null : snap.remaining,
        value: expired ? '待更新' : snap.remaining.toFixed(2) + '%',
        when: shortDate(snap.reset_day) + ' UTC',
        expired, stale, observed, source,
      });
    }
    const cursor = data.snapshots.cursor;
    if (Number.isFinite(cursor?.total_percent_used) && cursor.total_percent_used >= 0) {
      const end = cursor.billing_cycle_end;
      addWindow('Cursor 账期', Math.max(0, 100 - cursor.total_percent_used),
        end && !/^\d+$/.test(end) ? Date.parse(end) : end);
      const row = rows.at(-1);
      row.observed = cursor.synced_at || cursor.updated_at;
      row.source = 'Cursor 接口';
      row.stale = data.last_sync.find((s) => s.source === 'cursor')?.status !== 'ok' ||
        Date.now() - Date.parse(row.observed) > 86400000;
    }
  }
  if (key === 'deepseek')
    for (const b of snap?.balances || []) {
      if (b.total_balance != null)
        rows.push({ label: 'API 余额', value: b.currency + ' ' + b.total_balance, observed, source, stale });
    }
  if (key === 'openrouter' && snap?.remaining != null)
    rows.push({ label: 'API 余额', value: '$' + snap.remaining.toFixed(2), observed, source, stale });
  if (custom) {
    const { unit, amount } = custom;
    if (unit === 'monthly') {
      const left = Math.max(0, amount - plan.month_used);
      rows.push({
        label: '本月预算',
        percent: (100 * left) / amount,
        value: fmt(left) + ' Tokens',
        extra: '已用 ' + fmt(plan.month_used) + ' / ' + fmt(amount),
        source: '本机估算',
        observed: custom.updated_at,
      });
    } else {
      rows.push({
        label: '手动登记',
        value:
          unit === 'percent'
            ? remainingText(amount)
            : unit === 'tokens'
              ? fmt(amount) + ' Tokens'
              : unit.toUpperCase() + ' ' + fmt(amount),
        percent: unit === 'percent' ? amount : null,
        source: '手动登记',
        observed: custom.updated_at,
      });
    }
  }
  let hint = '可手动设置';
  if (key) {
    if (latest?.status === 'error') hint = latest.message.includes('401') ? '登录验证失败' : '同步失败';
    else if (latest?.status === 'skipped')
      hint = {
        glm: '未配置 OpenCode',
        gemini: '未配置 Antigravity',
        deepseek: '未设置密钥',
        openrouter: '未设置密钥',
        grok: grokAuto ? '暂未读到周额度' : '登录 X 并同步',
        codex: '未找到日志',
      }[key];
    else hint = '暂无额度数据';
  }
  return { plan, rows, hint, custom, latest };
}
function planList() {
  const order = [
    'chatgpt',
    'glm',
    'gemini',
    'x-super',
    'claude-code',
    'deepseek',
    'openrouter',
    'openai-api',
    'claude-api',
    'other-local',
    'manual',
  ];
  return data.plans
    .map(quotasFor)
    .sort(
      (a, b) =>
        Number(!!b.rows.length) - Number(!!a.rows.length) ||
        order.indexOf(a.plan.id) - order.indexOf(b.plan.id),
    );
}
function planTitle(p) {
  if (p.id === 'x-super') return 'X Super · Grok';
  const level = data.snapshots.glm?.level;
  return p.id === 'glm' && level ? 'GLM ' + level.toUpperCase() : p.name;
}
function meter(q) {
  const color = q.percent <= 10 ? 'var(--bad)' : q.percent <= 25 ? 'var(--warn)' : 'var(--mint)';
  return q.percent == null
    ? ''
    : `<span class="meter"><i style="width:${q.percent}%;background:${color}"></i></span>`;
}
function quotaLine(q) {
  const meta = [q.source, dateTimeHK(q.observed), q.when ? '重置 ' + q.when : '', q.extra]
    .filter(Boolean)
    .join(' · ');
  return `<span class="quotaLine" title="${esc(meta)}"><span>${esc(q.label)}${q.stale && !q.expired ? ' · 上次' : ''}</span>${meter(q)}<b>${esc(q.value)}</b></span>`;
}
function cardTime(row) {
  if (row.expired) return '待更新';
  const stamp = dateTimeHK(row.observed);
  const time = stamp.slice(0, 5) === dateTimeHK(Date.now()).slice(0, 5) ? stamp.slice(-5) : stamp;
  if (row.source === 'Codex 账号' || row.source === 'Codex 日志') {
    if (syncing) return '同步中…';
    return (row.source === 'Codex 日志' ? '日志 ' : '账号 ') + time;
  }
  return time;
}
function renderBalances() {
  const plans = planList();
  const active = plans.filter((p) => p.rows.length || p.plan.id === 'x-super');
  $('balances').innerHTML =
    `<div class="quotaHead"><h2>套餐剩余额度</h2>${accountLinks()}<button type="button" class="soft keyLink" data-deepseek>DeepSeek 密钥</button><button id="showPlans">全部套餐 ${icon('right')}</button></div>
    <div class="quotaGrid">${
      active
        .map(
          ({ plan, rows }) => !rows.length
            ? `<button class="quotaCard" data-x-action="link" ${waitingForGrok ? 'disabled' : ''}>
              <span class="qTitle">X Super · Grok</span>
              <span class="quotaLine">${waitingForGrok ? '请保持 Grok 概览页打开' : grokAuto ? '暂未读到周额度 · 查看 Grok' : '登录 X · 每 15 分钟刷新'}</span></button>`
            : `<button class="quotaCard" data-plan="${esc(plan.id)}">
      <span class="qTitle">${esc(planTitle(plan))}<small>${esc(cardTime(rows[0]))}</small></span>
      ${rows.map(quotaLine).join('')}
      ${cardUsage(plan, rows[0])}</button>`,
        )
        .join('') || '<p>同步后显示可用额度，也可在「全部套餐」中手动设置。</p>'
    }</div>`;
  $('showPlans').onclick = () => {
    setTab('plan');
    renderTable();
    document.querySelector('.toolbar').scrollIntoView({ block: 'start' });
  };
  all('.quotaCard[data-plan]').forEach((el) => (el.onclick = () => editQuota(el.dataset.plan)));
}
function cardUsage(plan, quota) {
  const usage = data.by_plan.find(r => r.plan_id === plan.id);
  const interval = {0:'全部历史', 1:'今天', 7:'近 7 天', 30:'近 30 天'}[data.days];
  const text = usage ? compact(usage.total_tokens) + ' Tokens' : '暂无记录';
  const reset = (quota.source === 'Grok 控制台' || plan.id === 'chatgpt') && quota.when && !quota.expired
    ? esc(quota.when) + ' 重置' : '';
  return `<span class="cardUsage"><span title="${usage ? fmt(usage.total_tokens) + ' Tokens' : '所选时段没有本地 Token 记录'}">${interval} · ${text}</span><span>${reset}</span></span>`;
}
function renderPlanRows(search) {
  const plans = planList().filter(({ plan }) =>
    (plan.name + ' ' + planTitle(plan)).toLowerCase().includes(search),
  );
  const usage = data.by_plan;
  $('rows').innerHTML =
    '<div class="qRow qCols"><span>套餐 / 查看明细</span><span>所选时段用量</span><span>剩余额度 · 点击设置</span></div>' +
    (plans
      .map(({ plan, rows, hint }) => {
        const r = usage.find((r) => r.plan_id === plan.id);
        const caption = r
          ? '输入 ' +
            fmt(r.input_tokens) +
            ' · 输出 ' +
            fmt(r.output_tokens) +
            ' · 占比 ' +
            remainingText(totals.total ? (r.total_tokens / totals.total) * 100 : 0)
          : '暂无用量记录';
        return `<div class="qRow">
        <button class="planUsage" title="${esc(caption)}"><span>${esc(planTitle(plan))}</span><span>${r ? fmt(r.total_tokens) : '—'}</span></button>
        <button class="planQuota">${rows.length ? rows.map(quotaLine).join('') : '<span>' + esc(hint) + ' ＋</span>'}</button></div>`;
      })
      .join('') || empty('没有匹配的套餐'));
  all('.planUsage').forEach(
    (b, i) => (b.onclick = () => drill({ plan: plans[i].plan.id }, plans[i].plan.name)),
  );
  all('.planQuota').forEach((b, i) => {
    const {plan, rows} = plans[i];
    if (plan.id === 'deepseek' && !rows.length) {
      b.textContent = data.keys.deepseek ? '更新 API 密钥' : '输入 API 密钥';
      b.dataset.deepseek = '';
    } else b.onclick = () => editQuota(plan.id);
  });
}
function editQuota(id) {
  const { plan, rows, custom, hint, latest } = quotasFor(data.plans.find((p) => p.id === id));
  const form = $('quota');
  form.reset();
  form.dataset.plan = id;
  $('quotaDetails').innerHTML =
    rows
      .map((q) => {
        const status = q.expired ? '已到重置时间，请同步新记录' : q.stale ? '上次记录' : '';
        const meta = [q.source, dateTimeHK(q.observed), q.when ? '重置 ' + q.when : '', status]
          .filter(Boolean)
          .join(' · ');
        return `<div class="limitDetail">${quotaLine(q)}<p>${esc(q.extra || '')} ${esc(meta)}</p></div>`;
      })
      .join('') || `<p>${esc(hint)}。可登记平台上显示的剩余值，或设置每月预算。</p>`;
  if (id === 'x-super') {
    $('quotaDetails').insertAdjacentHTML('afterbegin', `<div class="accountHelp">${accountLinks(true)}
      <p>${grokAuto ? '应用运行时每 15 分钟自动读取一次周额度。关闭自动刷新会保留本机登录状态。' :
      '在独立的 Grok 窗口登录一次，应用运行时每 15 分钟自动更新，无需保留浏览器标签页。'}</p></div>`);
  }
  if (id === 'deepseek')
    $('quotaDetails').insertAdjacentHTML('afterbegin', '<button type="button" class="soft" data-deepseek>设置 DeepSeek 密钥</button>');
  if (latest?.status === 'error')
    $('quotaDetails').insertAdjacentHTML('beforeend', `<p class="warn">${esc(latest.message)}</p>`);
  if (custom) {
    $('unit').value = custom.unit;
    $('amount').value = custom.amount;
  }
  $('removeQuota').hidden = !custom;
  quotaInput();
  openDialog('quotaEditor');
  $('title').textContent = planTitle(plan) + ' · 剩余额度';
}
function quotaInput() {
  const unit = $('unit').value;
  const monthly = unit === 'monthly';
  $('amount').step = monthly || unit === 'tokens' ? '1' : 'any';
  $('amount').max = unit === 'percent' ? 100 : Number.MAX_SAFE_INTEGER;
  $('amount').min = monthly ? 1 : 0;
  $('quotaHint').textContent = monthly
    ? '每月 1 日起，按香港时间扣除本机记录的输入和输出，仅供预算参考。'
    : '手填值按登记时间展示，不自动扣减。已有的同步额度会保留。';
}

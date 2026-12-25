var RANGES = [['1d', '24 小时'], ['7d', '7 天'], ['30d', '30 天'], ['90d', '90 天'], ['all', '全部']];
var TZ_CHOICES = [['auto', '自动'], ['480', 'UTC+8'], ['540', 'UTC+9'], ['420', 'UTC+7'], ['0', 'UTC+0'], ['60', 'UTC+1'], ['-300', 'UTC-5'], ['-480', 'UTC-8']];
var REGION_NAMES = { TW: '中国台湾', HK: '中国香港', MO: '中国澳门' };
var UNKNOWN = '未知';
var OTHER = '其他';
var ROWS_SHOWN = 10;
var POLL_MS = 5000;

var regionNames = new Intl.DisplayNames(['zh-CN'], { type: 'region' });
var languageNames = new Intl.DisplayNames(['zh-CN'], { type: 'language' });
var range = tzLoad('win', '30d');
if (!RANGES.some(function (r) { return r[0] === range; })) range = '30d';
var expanded = {};
var trendChart = null;
var latest = null;

function byId(id) {
  return document.getElementById(id);
}

function esc(s) {
  return String(s == null ? '' : s)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function regionName(code) {
  if (!/^([A-Z]{2}|[0-9]{3})$/.test(code)) return code;
  return REGION_NAMES[code] || regionNames.of(code);
}

function languageName(tag) {
  try {
    var loc = new Intl.Locale(tag.replace(/_/g, '-'));
    if (loc.language !== 'zh') return languageNames.of(loc.language);
    return languageNames.of('zh-' + loc.maximize().script);
  } catch (e) {
    return tag;
  }
}

function tally(d, name) {
  var sums = {};
  d.labels.forEach(function (label, i) {
    var key = name(label);
    sums[key] = (sums[key] || 0) + d.values[i];
  });
  return Object.keys(sums).map(function (key) { return [key, sums[key]]; }).sort(byCount);
}

function rank(label) {
  return label === UNKNOWN ? 2 : label === OTHER ? 1 : 0;
}

function byCount(a, b) {
  return rank(a[0]) - rank(b[0]) || b[1] - a[1] || a[0].localeCompare(b[0], 'zh-CN');
}

function byVersion(a, b) {
  return rank(a[0]) - rank(b[0]) || b[0].localeCompare(a[0], 'en', { numeric: true });
}

function same(label) {
  return label;
}

function percent(part, whole) {
  var p = whole ? part * 100 / whole : 0;
  return p > 0 && p < 1 ? '<1%' : Math.round(p) + '%';
}

function renderShare(id, rows) {
  var list = byId(id);
  var total = rows.reduce(function (sum, r) { return sum + r[1]; }, 0);
  var old = {};
  Array.prototype.forEach.call(list.children, function (li) { old[li.dataset.name] = li; });
  var shown = expanded[id] ? rows : rows.slice(0, ROWS_SHOWN);
  var items = shown.map(function (row) {
    var li = old[row[0]] || shareRow(row[0]);
    li.children[0].style.width = (total ? row[1] * 100 / total : 0) + '%';
    li.children[2].textContent = row[1].toLocaleString();
    li.children[3].textContent = percent(row[1], total);
    return li;
  });
  var unchanged = items.length === list.children.length &&
    items.every(function (li, i) { return li === list.children[i]; });
  if (!unchanged) list.replaceChildren.apply(list, items);
  renderMore(list, id, rows.length);
}

function shareRow(name) {
  var li = document.createElement('li');
  li.dataset.name = name;
  li.innerHTML = '<span class="bar"></span><span class="name"></span><span class="count"></span><span class="part"></span>';
  li.children[1].textContent = name;
  li.children[1].title = name;
  return li;
}

function renderMore(list, id, count) {
  var button = byId(id + '-more');
  if (!button) {
    button = document.createElement('button');
    button.id = id + '-more';
    button.className = 'more';
    button.onclick = function () {
      expanded[id] = !expanded[id];
      render(latest);
    };
    list.after(button);
  }
  button.hidden = count <= ROWS_SHOWN;
  button.textContent = expanded[id] ? '收起' : '显示全部 ' + count + ' 项';
  button.setAttribute('aria-expanded', String(!!expanded[id]));
}

function renderTickets(rows) {
  byId('tickets').innerHTML = rows.length ? rows.map(function (r) {
    return '<tr' + (r.handled ? ' class="done"' : '') + '>' +
      '<td><a href="' + esc(PREFIX) + '/' + esc(r.ticket) + '">' + esc(r.preview) + '</a></td>' +
      '<td>' + esc(r.kind) + '</td><td>' + esc(r.version || '-') + '</td>' +
      '<td>' + esc(r.contact || '-') + '</td><td>' + esc(fmtTs(r.ts)) + '</td>' +
      '<td>' + (r.handled ? '已处理' : '待处理') + '</td></tr>';
  }).join('') : '<tr><td colspan="6" class="empty">暂无工单</td></tr>';
}

function renderTrend(d) {
  if (!d) return;
  var hourly = d.window === '1d';
  byId('trend-title').textContent = hourly ? '每小时活跃设备' : '每日活跃设备（UTC 日期）';
  if (!window.Chart) return;
  if (!trendChart) trendChart = newTrend();
  trendChart.data.labels = d.trend.labels;
  trendChart.data.datasets[0].data = d.trend.values;
  trendChart.update('none');
}

function shortDate(label) {
  return label.length === 10 ? label.slice(5) : label;
}

function newTrend() {
  Chart.defaults.color = '#a1a1aa';
  Chart.defaults.font.family = getComputedStyle(document.body).fontFamily;
  return new Chart(byId('trend'), {
    type: 'line',
    data: {
      labels: [],
      datasets: [{
        borderColor: '#3b82f6',
        backgroundColor: '#3b82f6',
        borderWidth: 2,
        pointRadius: 0,
        pointHoverRadius: 4,
        segment: {
          borderDash: function (c) { return c.p1DataIndex === c.chart.data.labels.length - 1 ? [4, 4] : undefined; }
        }
      }]
    },
    options: {
      maintainAspectRatio: false,
      animation: false,
      interaction: { intersect: false, mode: 'index' },
      plugins: {
        legend: { display: false },
        tooltip: {
          displayColors: false,
          callbacks: {
            title: function (items) {
              var item = items[0];
              return item.label + (item.dataIndex === item.chart.data.labels.length - 1 ? ' 至今' : '');
            },
            label: function (item) { return item.formattedValue + ' 台'; }
          }
        }
      },
      scales: {
        x: {
          grid: { display: false },
          border: { display: false },
          ticks: { maxTicksLimit: 8, maxRotation: 0, callback: function (v) { return shortDate(this.getLabelForValue(v)); } }
        },
        y: {
          beginAtZero: true,
          border: { display: false },
          grid: { color: '#26262c' },
          ticks: { precision: 0, maxTicksLimit: 5 }
        }
      }
    }
  });
}

function setNumber(id, value) {
  byId(id).textContent = Number(value).toLocaleString();
}

function render(d) {
  latest = d;
  var all = d.window === 'all';
  byId('n-active').previousElementSibling.textContent = all ? '累计设备' : '活跃设备';
  byId('n-fresh').parentNode.hidden = all;
  byId('n-users').parentNode.hidden = all;
  setNumber('n-active', d.active);
  setNumber('n-fresh', d.fresh);
  setNumber('n-online', d.online);
  setNumber('n-users', d.users);
  renderTrend(d);
  renderShare('versions', tally(d.versions, same).sort(byVersion));
  renderShare('os', tally(d.os, same));
  renderShare('locales', tally(d.locales, languageName));
  renderShare('regions', tally(d.regions, regionName));
  renderTickets(d.rows);
}

function poll() {
  var asked = range;
  fetch(PREFIX + '/data?tzoff=' + tzOffset() + '&window=' + asked, { credentials: 'same-origin' })
    .then(function (r) {
      if (r.status === 401) location.reload();
      return r.ok ? r.json() : Promise.reject();
    })
    .then(function (d) {
      if (asked !== range) return;
      render(d);
      byId('main').classList.remove('stale');
      byId('sync').textContent = '';
    })
    .catch(function () {
      if (asked === range) byId('sync').textContent = '更新失败，正在重试';
    });
}

function renderRange() {
  byId('range').innerHTML = RANGES.map(function (r) {
    return '<button type="button" data-range="' + r[0] + '" aria-pressed="' + (r[0] === range) + '">' + r[1] + '</button>';
  }).join('');
}

byId('range').onclick = function (e) {
  var next = e.target.dataset.range;
  if (!next || next === range) return;
  range = next;
  tzSave('win', range);
  Array.prototype.forEach.call(this.children, function (b) {
    b.setAttribute('aria-pressed', String(b.dataset.range === range));
  });
  byId('main').classList.add('stale');
  poll();
};

byId('tz').innerHTML = TZ_CHOICES.map(function (c) {
  return '<option value="' + c[0] + '"' + (c[0] === tzLoad('tz', 'auto') ? ' selected' : '') + '>' + c[1] + '</option>';
}).join('');
byId('tz').onchange = function () {
  tzSave('tz', this.value);
  poll();
};

renderRange();
if (DATA.window === range) render(DATA);
poll();
setInterval(poll, POLL_MS);

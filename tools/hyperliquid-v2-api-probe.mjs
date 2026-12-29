import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

const now = Date.now();
const outArg = process.argv.indexOf('--out');
const out = outArg >= 0 ? process.argv[outArg + 1] : path.join('ext/quantfalcon-native/fixtures/hyperliquid', `${new Date(now).toISOString().slice(0, 10)}-v2`);
fs.mkdirSync(out, { recursive: true });
const report = { capturedAt: new Date(now).toISOString(), rest: {}, dexes: [], spot: [], websocket: {} };
const save = (name, data) => fs.writeFileSync(path.join(out, name), typeof data === 'string' ? data : JSON.stringify(data, null, 2));

async function rest(name, body) {
  try {
    const res = await fetch('https://api.hyperliquid.xyz/info', {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body), signal: AbortSignal.timeout(20000),
    });
    const raw = await res.text();
    let data = null;
    try { data = JSON.parse(raw); } catch {}
    save(`rest-${name}.json`, raw);
    report.rest[name] = { request: body, status: res.status, bytes: Buffer.byteLength(raw) };
    console.log(name, res.status, Buffer.byteLength(raw));
    return res.ok ? data : null;
  } catch (e) {
    report.rest[name] = { request: body, error: String(e) };
    console.log(name, String(e));
    return null;
  }
}

const dexes = await rest('perpDexs', { type: 'perpDexs' });
const categories = await rest('perpCategories', { type: 'perpCategories' });
const annotations = await rest('perpConciseAnnotations', { type: 'perpConciseAnnotations' });
const spot = await rest('spotMetaAndAssetCtxs', { type: 'spotMetaAndAssetCtxs' });
await rest('spotMeta', { type: 'spotMeta' });

let hip = null;
for (const d of dexes ?? []) {
  if (!d?.name) continue;
  const data = await rest(`hip3-${d.name}-metaAndAssetCtxs`, { type: 'metaAndAssetCtxs', dex: d.name });
  if (!Array.isArray(data)) {
    report.dexes.push({ dex: d.name, error: 'unavailable' });
    continue;
  }
  const [m, ctx] = data;
  const fields = [...new Set((ctx ?? []).flatMap(c => Object.keys(c ?? {})))].sort();
  report.dexes.push({
    dex: d.name, fullName: d.fullName ?? null, collateralToken: m.collateralToken ?? null,
    total: m.universe.length, contexts: ctx.length, aligned: m.universe.length === ctx.length,
    delisted: m.universe.filter(x => x.isDelisted).length,
    availability: Object.fromEntries(fields.map(f => [f, ctx.filter(c => c?.[f] != null).length])),
    contracts: m.universe.map((u, i) => ({ ...u, context: m.universe.length === ctx.length ? ctx[i] : null })),
  });
  if (!hip || d.name === 'xyz') {
    const active = m.universe.map((u, i) => ({ u, c: ctx[i] })).filter(x => !x.u.isDelisted);
    active.sort((a, b) => Number(b.c?.dayNtlVlm ?? 0) - Number(a.c?.dayNtlVlm ?? 0));
    if (active[0]) hip = { dex: d.name, coin: active[0].u.name };
  }
}

let pair = null;
if (Array.isArray(spot)) {
  const [m, ctx] = spot;
  const tokens = new Map(m.tokens.map(t => [t.index, t]));
  const byCoin = new Map(ctx.filter(c => c?.coin).map(c => [c.coin, c]));
  report.spotCounts = { tokens: m.tokens.length, pairs: m.universe.length, contexts: ctx.length, contextsWithCoin: byCoin.size };
  report.spot = m.universe.map((p, i) => {
    const base = tokens.get(p.tokens?.[0]), quote = tokens.get(p.tokens?.[1]);
    const c = byCoin.get(p.name) ?? (m.universe.length === ctx.length ? ctx[i] : null);
    return {
      apiCoin: p.name, pairIndex: p.index, baseTokenIndex: p.tokens?.[0], quoteTokenIndex: p.tokens?.[1],
      base: base?.name ?? null, quote: quote?.name ?? null, baseTokenId: base?.tokenId ?? null,
      display: base && quote ? `${base.name}/${quote.name}` : null, canonical: p.isCanonical,
      dayNtlVlm: c?.dayNtlVlm ?? null,
    };
  });
  pair = [...report.spot].filter(p => p.display).sort((a, b) => Number(b.dayNtlVlm) - Number(a.dayNtlVlm))[0] ?? null;
}
report.categories = [...new Set((categories ?? []).map(x => x[1]))];
report.annotationCount = Array.isArray(annotations) ? annotations.length : null;

if (hip) {
  await rest('hip3-meta', { type: 'meta', dex: hip.dex });
  await rest('hip3-perpAnnotation', { type: 'perpAnnotation', coin: hip.coin });
  await rest('hip3-perpDexStatus', { type: 'perpDexStatus', dex: hip.dex });
  await rest('hip3-perpDexLimits', { type: 'perpDexLimits', dex: hip.dex });
  await rest('hip3-perpsAtOpenInterestCap', { type: 'perpsAtOpenInterestCap', dex: hip.dex });
  await rest('hip3-fundingHistory', { type: 'fundingHistory', coin: hip.coin, startTime: now - 3 * 86400000, endTime: now });
}
await rest('allPerpMetas', { type: 'allPerpMetas' });
if (pair) await rest('spot-tokenDetails', { type: 'tokenDetails', tokenId: pair.baseTokenId });

for (const [kind, coin] of [['hip3', hip?.coin], ['spot', pair?.apiCoin]]) {
  if (!coin) continue;
  await rest(`${kind}-l2Book`, { type: 'l2Book', coin });
  await rest(`${kind}-recentTrades`, { type: 'recentTrades', coin });
  await rest(`${kind}-candleSnapshot`, { type: 'candleSnapshot', req: { coin, interval: '1d', startTime: now - 5 * 86400000, endTime: now } });
}

const subs = [{ type: 'pac' }, { type: 'sac' }];
for (const coin of [hip?.coin, pair?.apiCoin].filter(Boolean)) {
  subs.push({ type: 'l2', c: coin }, { type: 'l2Book', coin }, { type: 'bbo', coin }, { type: 'trades', coin },
    { type: 'candle', coin, interval: '1m' }, { type: 'activeAssetCtx', coin });
}
const messages = {};
await new Promise(resolve => {
  const ws = new WebSocket('wss://api.hyperliquid.xyz/ws');
  let timer;
  const finish = () => { clearTimeout(timer); try { ws.close(); } catch {} resolve(); };
  timer = setTimeout(finish, 15000);
  ws.onopen = () => { for (const subscription of subs) ws.send(JSON.stringify({ method: 'subscribe', subscription })); };
  ws.onerror = e => { report.websocket.error = String(e.message ?? e.type ?? 'websocket error'); };
  ws.onmessage = e => {
    const msg = JSON.parse(String(e.data));
    const ch = msg.channel;
    const d = msg.data;
    let coin = Array.isArray(d) ? d[0]?.coin ?? d[0]?.s : d?.coin ?? d?.s?.coin ?? d?.s;
    if (ch === 'l2') {
      coin = d?.s?.coin;
      try {
        if (!coin && typeof d?.c === 'string') coin = JSON.parse(zlib.inflateRawSync(Buffer.from(d.c, 'base64'))).c;
        if (!coin && d?.u) coin = d.u.c;
      } catch {}
    }
    const kind = ch === 'pac' || ch === 'sac' ? ch
      : `${coin === hip?.coin ? 'hip3' : coin === pair?.apiCoin ? 'spot' : 'other'}-${ch}`;
    messages[kind] ??= [];
    if (messages[kind].length < 8) messages[kind].push(msg);
    const stats = report.websocket[kind] ??= { count: 0, samples: [] };
    stats.count++;
    if (stats.samples.length < 3) {
      try {
        let sample = d;
        if ((ch === 'pac' || ch === 'sac') && typeof d === 'string') {
          sample = JSON.parse(zlib.inflateRawSync(Buffer.from(d, 'base64')).toString('utf8'));
          if (ch === 'pac' && Array.isArray(sample)) sample = sample.map(([dex, rows]) => ({ dex, rows: rows.length, first: rows.slice(0, 2) }));
          else if (ch === 'sac' && sample && typeof sample === 'object' && !Array.isArray(sample)) sample = { count: Object.keys(sample).length, first: Object.entries(sample).slice(0, 3) };
        }
        stats.samples.push(JSON.stringify(sample)?.slice(0, 1800));
      } catch (err) { stats.samples.push(String(err)); }
    }
  };
});
for (const [kind, list] of Object.entries(messages)) save(`ws-${kind}.json`, list);
report.selected = { hip, pair };
save('report.json', report);
console.log(JSON.stringify({
  out, selected: report.selected,
  dexes: report.dexes.map(({ contracts, ...rest }) => rest),
  spotCounts: report.spotCounts, categories: report.categories, websocket: report.websocket,
}, null, 2));

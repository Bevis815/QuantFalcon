import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

const args = process.argv.slice(2);
const testnet = args.includes('--testnet');
const outArg = args.indexOf('--out');
const now = Date.now();
const date = new Date(now).toISOString().slice(0, 10);
const out = outArg >= 0 ? args[outArg + 1] : path.join('ext/quantfalcon-native/fixtures/hyperliquid', `${testnet ? 'testnet-' : ''}${date}`);
fs.mkdirSync(out, { recursive: true });
const host = testnet ? 'api.hyperliquid-testnet.xyz' : 'api.hyperliquid.xyz';
const report = { capturedAt: new Date(now).toISOString(), host, rest: {}, websocket: {} };
const save = (name, data) => fs.writeFileSync(path.join(out, name), typeof data === 'string' ? data : JSON.stringify(data, null, 2));

async function rest(name, body) {
  try {
    const res = await fetch(`https://${host}/info`, {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body), signal: AbortSignal.timeout(15000),
    });
    const raw = await res.text();
    let data = null;
    try { data = JSON.parse(raw); } catch {}
    save(`rest-${name}.json`, raw);
    report.rest[name] = { request: body, status: res.status, bytes: Buffer.byteLength(raw), count: Array.isArray(data) ? data.length : null };
    return data;
  } catch (e) {
    report.rest[name] = { request: body, error: String(e) };
    return null;
  }
}

const meta = await rest('metaAndAssetCtxs', { type: 'metaAndAssetCtxs', dex: '' });
await rest('meta', { type: 'meta', dex: '' });
const coin = meta?.[0]?.universe?.find(x => x.name === 'BTC')?.name ?? meta?.[0]?.universe?.[0]?.name;
if (meta) {
  const [m, ctx] = meta;
  const fields = [...new Set(ctx.flatMap(c => Object.keys(c ?? {})))].sort();
  report.market = {
    universe: m.universe.length, contexts: ctx.length,
    delisted: m.universe.filter(x => x.isDelisted === true).length,
    fields: Object.fromEntries(fields.map(f => [f, {
      missing: ctx.filter(c => !c || !Object.hasOwn(c, f)).length,
      null: ctx.filter(c => c && Object.hasOwn(c, f) && c[f] === null).length,
    }])),
  };
}
await rest('l2Book', { type: 'l2Book', coin });
const intervals = ['1m','3m','5m','15m','30m','1h','2h','4h','8h','12h','1d','3d','1w','1M'];
const minute = 60000;
const durations = { '1m':1,'3m':3,'5m':5,'15m':15,'30m':30,'1h':60,'2h':120,'4h':240,'8h':480,'12h':720,'1d':1440,'3d':4320,'1w':10080,'1M':44640 };
for (const interval of intervals) {
  // Windows file names are case-insensitive; keep 1m and 1M distinct.
  const fileInterval = interval === '1M' ? 'monthly' : interval;
  await rest(`candleSnapshot-${fileInterval}`, { type:'candleSnapshot', req:{coin, interval, startTime: now - durations[interval]*minute*5, endTime:now} });
}
await rest('recentTrades', { type:'recentTrades', coin });
await rest('fundingHistory', { type:'fundingHistory', coin, startTime: now - 3*86400000, endTime:now });
await rest('predictedFundings', { type:'predictedFundings' });

const subs = [
 {type:'pac'}, {type:'l2',c:coin}, {type:'bbo',coin}, {type:'trades',coin},
 {type:'candle',coin,interval:'1m'}, {type:'candle',coin,interval:'1d'},
];
const messages = {};
const counts = {};
await new Promise((resolve) => {
  const ws = new WebSocket(`wss://${host}/ws`);
  let timer;
  const finish = () => { clearTimeout(timer); try { ws.close(); } catch {} resolve(); };
  timer = setTimeout(finish, 20000);
  ws.onopen = () => { for (const subscription of subs) ws.send(JSON.stringify({method:'subscribe',subscription})); };
  ws.onerror = e => { report.websocket.error = String(e.message ?? e.type ?? 'websocket error'); };
  ws.onmessage = e => {
    const raw = String(e.data);
    const msg = JSON.parse(raw);
    const ch = msg.channel;
    let kind = ch;
    if (ch === 'l2') kind += ':' + Object.keys(msg.data ?? {}).join(',');
    counts[kind] = (counts[kind] ?? 0) + 1;
    messages[ch] ??= [];
    if (messages[ch].length < (ch === 'pac' || ch === 'l2' ? 12 : 8)) messages[ch].push(msg);
    const stats = report.websocket[kind] ??= { count:0, samples:[] };
    stats.count++;
    if (stats.samples.length < 3) {
      const s = { outerType: typeof msg.data, keys: msg.data && typeof msg.data === 'object' && !Array.isArray(msg.data) ? Object.keys(msg.data) : null };
      try {
        const packed = ch === 'pac' ? msg.data : ch === 'l2' ? msg.data?.c : null;
        if (typeof packed === 'string') {
          const dec = zlib.inflateRawSync(Buffer.from(packed,'base64')).toString('utf8');
          s.compressedLength = packed.length; s.decompressedBytes = Buffer.byteLength(dec);
          const parsed = JSON.parse(dec);
          s.decoded = ch === 'pac' ? parsed.map(([dex, rows]) => ({dex, rows:rows.length, first:rows.slice(0,2)})) : parsed;
        } else if (ch === 'l2') {
          s.decoded = msg.data?.s ? {coin:msg.data.s.coin,time:msg.data.s.time,levels:msg.data.s.levels.map(x=>x.length)} : msg.data;
        }
      } catch (err) { s.decodeError = String(err); }
      stats.samples.push(s);
    }
  };
});
for (const [ch, list] of Object.entries(messages)) save(`ws-${ch}.json`, list);
save('report.json', report);
console.log(JSON.stringify({out, ...report}, null, 2));

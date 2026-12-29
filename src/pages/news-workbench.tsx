// SPDX-License-Identifier: GPL-3.0-only
import { tr } from "../i18n";
import { changeBase } from "./quote-display";
import { computed, effect, Scroll, signal, View, WebView } from "nsh";
import { Canvas, Text } from "../ui/localized";
import type { CanvasRenderingContext2D, CanvasSize } from "nsh";
import { Window } from "nsh/desktop";
import { Core, type InfoChainDto, type NewsArticleDto, type NewsItemDto } from "quantfalcon-native";
import { klineSymbol, liveQuoteTick } from "../store";
import {
  consensusColor,
  htmlToText,
  articleDocument,
  newsDate,
  ringHit,
  seatSplit,
  symbolCode,
  volumeText,
} from "./news-format";

const LINE = "#be140a";
const FONT = "Microsoft YaHei";
const REFRESH_MS = 60_000;
const RETRY_MS = 15_000;

const chain = signal<InfoChainDto | null>(null);
const chainNote = signal("");
const news = signal<NewsItemDto[] | null>(null);
const newsNote = signal("");
const events = signal<NewsItemDto[] | null>(null);
const eventsNote = signal("");
const serverNote = signal("");
export const newsServerNote = () => serverNote();
const newsTab = signal(1);
const selectedNews = signal("");
const seatTop = signal(5);
const seatHover = signal<"long" | "short" | null>(null);
const eventsExpanded = signal(false);

let loadedKey = "";
let nextLoadAt = 0;
let loadSequence = 0;
let nextLoginAt = 0;

function setRows(target: typeof news, rows: NewsItemDto[]) {
  const old = target();
  if (old && old.length === rows.length && old.every((row, i) => row.id === rows[i].id && row.title === rows[i].title)) return;
  target.set(rows);
}

function clearChain(all: boolean) {
  news.set(null);
  newsNote.set("");
  selectedNews.set("");
  if (!all) return;
  chain.set(null);
  chainNote.set("");
  events.set(null);
  eventsNote.set("");
  seatHover.set(null);
}

const LOGIN_WAIT_MS = 8000;

/** Logs in when needed. Returns true once the news server accepted the login. */
export function ensureLogin(): boolean {
  let status = Core.newsStatus();
  if (status.authenticated) {
    serverNote.set("");
    return true;
  }
  const waiting = status.phase === "connecting" || status.phase === "logging_in";
  if (!waiting && Date.now() >= nextLoginAt) {
    nextLoginAt = Date.now() + (status.phase === "rejected" ? REFRESH_MS : RETRY_MS);
    status = Core.newsLogin();
  }
  const failed = status.phase === "failed" || status.phase === "rejected";
  serverNote.set(failed ? `资讯服务器连接失败：${status.message}` : "正在连接资讯服务器…");
  return false;
}

/** Logs in when needed and waits for the answer. */
export async function newsReady(): Promise<boolean> {
  for (const end = Date.now() + LOGIN_WAIT_MS; Date.now() < end; await new Promise<void>((done) => setTimeout(done, 200))) {
    if (ensureLogin()) return true;
  }
  return false;
}

async function loadChain(symbol: string, tab: number) {
  const sequence = ++loadSequence;
  const current = () => sequence === loadSequence;
  let failed = false;
  const run = async <T,>(request: Promise<T>, apply: (value: T) => void, note: typeof newsNote) => {
    try {
      const value = await request;
      if (!current()) return;
      apply(value);
      note.set("");
    } catch (error) {
      if (!current()) return;
      failed = true;
      note.set(String(error));
    }
  };
  await Promise.all([
    run(Core.infoChainNews(symbol, tab), (rows) => setRows(news, rows), newsNote),
    run(Core.infoChain(symbol), (value) => chain.set(value), chainNote),
    run(Core.infoChainEvents(symbol), (rows) => setRows(events, rows), eventsNote),
  ]);
  if (current()) nextLoadAt = Date.now() + (failed ? RETRY_MS : REFRESH_MS);
}

function syncChain() {
  const symbol = klineSymbol();
  const tab = newsTab();
  const key = `${symbol}|${tab}`;
  if (key !== loadedKey) {
    clearChain(!loadedKey.startsWith(`${symbol}|`));
    loadedKey = key;
    loadSequence++;
    nextLoadAt = 0;
  }
  if (!symbol) return;
  try {
    if (!ensureLogin()) return;
  } catch (error) {
    serverNote.set(String(error));
    return;
  }
  if (Date.now() < nextLoadAt) return;
  nextLoadAt = Date.now() + REFRESH_MS;
  void loadChain(symbol, tab);
}

// The open article: in its own window from a 资讯链 title, inside the page from the 资讯 menu.
const articleOpen = signal(false);
const article = signal<NewsArticleDto | null>(null);
const articleNote = signal("");
const articlePlain = signal(false);
let articleSequence = 0;

/** Empties the reading pane of a 资讯 page. */
export function clearArticle() {
  articleSequence++;
  article.set(null);
  articleNote.set("");
}

export async function openArticle(id: string, inWindow = true) {
  const sequence = ++articleSequence;
  article.set(null);
  articleNote.set("正在读取正文…");
  articlePlain.set(false);
  articleOpen.set(inWindow);
  try {
    const loaded = await Core.newsFetchArticle(id);
    if (sequence !== articleSequence) return;
    article.set(loaded);
    articleNote.set("");
  } catch (error) {
    if (sequence === articleSequence) articleNote.set(String(error));
  }
}

function NewsRow(props: { row: NewsItemDto }) {
  const tone = () =>
    selectedNews() === props.row.id ? "text-[#dcdc0a]" : props.row.colour === 2 ? "text-[#ed4b4c]" : "text-[#afaeae]";
  return (
    <View
      class="h-[31px] shrink-0 flex-row items-center pl-[28px] pr-2"
      accessibilityLabel={`资讯 ${props.row.id}`}
      onPress={(event) => {
        selectedNews.set(props.row.id);
        if (event.clickCount === 2) void openArticle(props.row.id);
      }}
    >
      <Text class={`w-[120px] shrink-0 text-[14px] ${tone()}`}>{newsDate(props.row.time)}</Text>
      <Text class={`truncate min-w-0 flex-1 text-[14px] ${tone()}`}>{props.row.title}</Text>
    </View>
  );
}

function Note(props: { text: string }) {
  return (
    <View class="px-3 py-3">
      <Text class="text-[14px] text-[#808080]">{props.text}</Text>
    </View>
  );
}

function emptyText(loaded: boolean, note: string): string {
  if (!klineSymbol()) return "未选择合约";
  return note || serverNote() || (loaded ? "暂无内容" : "正在读取…");
}

function NewsList() {
  return (
    <View class="min-h-0 flex-col" style={{ flexGrow: 56, flexShrink: 1, flexBasis: 0 }}>
      <View class="h-[34px] shrink-0 flex-row border-b border-[#23262a] pl-[16px]">
        {[{ id: 1, label: "资讯" }, { id: 2, label: "公告" }].map((tab) => (
          <View
            class={`h-[34px] w-[62px] items-center justify-center border-b-2 ${newsTab() === tab.id ? "border-[#ed4b4c]" : "border-transparent"}`}
            accessibilityLabel={`资讯链${tab.label}`}
            onPress={() => {
              newsTab.set(tab.id);
              syncChain();
            }}
          >
            <Text class={`text-[14px] ${newsTab() === tab.id ? "text-[#ed4b4c]" : "text-[#afaeae]"}`}>{tab.label}</Text>
          </View>
        ))}
      </View>
      {news()?.length ? (
        <Scroll class="min-h-0 flex-1">
          <View class="py-[10px]">{(news() ?? []).map((row) => <NewsRow row={row} />)}</View>
        </Scroll>
      ) : (
        <Note text={emptyText(news() !== null, newsNote())} />
      )}
    </View>
  );
}

const split = computed(() => seatSplit(chain()?.seats ?? [], seatTop()));

function ringGeometry(size: CanvasSize) {
  const outer = Math.max(20, Math.min(size.height * 0.456, size.width * 0.4));
  return { x: size.width / 2, y: size.height - outer - 6, outer, inner: outer * 0.485 };
}

function drawRing(cx: CanvasRenderingContext2D, size: CanvasSize) {
  const data = split();
  if (!data) return;
  const hover = seatHover();
  const { x, y, outer, inner } = ringGeometry(size);
  const top = -Math.PI / 2;
  const turn = Math.PI * 2 * data.shortShare;
  const sector = (from: number, to: number, color: string) => {
    cx.beginPath();
    cx.arc(x, y, outer, from, to);
    cx.arc(x, y, inner, to, from, true);
    cx.closePath();
    cx.fillStyle = color;
    cx.fill();
  };
  const red = hover === "long" ? "#d73e3e" : "#be3131";
  const green = hover === "short" ? "#2e9855" : "#218445";
  if (data.shortShare > 0) sector(top, top + turn, green);
  if (data.shortShare < 1) sector(top + turn, top + Math.PI * 2, red);
  cx.textAlign = "center";
  cx.textBaseline = "middle";
  cx.fillStyle = "#ffffff";
  cx.font = `14px ${FONT}`;
  const label = (angle: number, value: number, share: number) => {
    const radius = (outer + inner) / 2;
    const lx = x + Math.cos(angle) * radius;
    const ly = y + Math.sin(angle) * radius;
    cx.fillText(volumeText(value), lx, ly - 10);
    cx.fillText(`${(share * 100).toFixed(2)}%`, lx, ly + 10);
  };
  if (data.short > 0) label(top + turn / 2, data.short, data.shortShare);
  if (data.long > 0) label(top + turn + (Math.PI * 2 - turn) / 2, data.long, 1 - data.shortShare);
  if (!hover) return;
  const long = hover === "long";
  cx.fillStyle = long ? red : green;
  cx.font = `30px ${FONT}`;
  cx.fillText(long ? "多单持仓量" : "空单持仓量", x, y - 25);
  cx.font = `22px ${FONT}`;
  cx.fillText(volumeText(long ? data.long : data.short), x, y + 7);
  cx.fillText(`${((long ? 1 - data.shortShare : data.shortShare) * 100).toFixed(2)}%`, x, y + 33);
}

function SeatPanel() {
  let ringSize: CanvasSize = { width: 0, height: 0 };
  return (
    <View class="min-h-0 flex-col border-t border-[#23262a]" style={{ flexGrow: 44, flexShrink: 1, flexBasis: 0 }}>
      <View class="relative h-[30px] shrink-0 flex-row items-center pl-[28px] pr-[18px]">
        {[5, 10, 20].map((top) => (
          <View class="w-[98px] flex-row items-center gap-1" accessibilityLabel={`席位前${top}`} onPress={() => seatTop.set(top)}>
            <View class={`h-[5px] w-[5px] rounded-full ${seatTop() === top ? "bg-[#ed4b4c]" : "bg-transparent"}`} />
            <Text class={`text-[14px] ${seatTop() === top ? "text-[#ed4b4c]" : "text-[#afaeae]"}`}>{`席位前${top}`}</Text>
          </View>
        ))}
        <Text class="truncate min-w-0 flex-1 text-center text-[13px] text-[#afaeae]">主力席位多空力量比</Text>
        <Text class="shrink-0 text-[14px] text-[#afaeae]">{`数据日期：${newsDate(chain()?.seatTime ?? "")}`}</Text>
      </View>
      {split() ? (
        <View
          class="relative min-h-0 flex-1"
          accessibilityLabel="席位环形图"
          onLayout={(event) => {
            ringSize = event.bounds.size;
          }}
          onMouseMove={(event) => {
            const data = split();
            const next = data ? ringHit(event.position, ringGeometry(ringSize), data.shortShare) : null;
            if (next !== seatHover()) seatHover.set(next);
          }}
          onMouseLeave={() => seatHover.set(null)}
        >
          <Canvas class="h-full w-full" style={{ pointerEvents: "none" }} draw={drawRing} />
          <View class="absolute bottom-[14px] right-[18px] gap-[10px]">
            {[["多单持仓量", "#be3131"], ["空单持仓量", "#218445"]].map(([label, color]) => (
              <View class="flex-row items-center gap-[16px]">
                <Text class="text-[13px] text-[#afaeae]">{label}</Text>
                <View class="h-[17px] w-[31px]" style={{ backgroundColor: color }} />
              </View>
            ))}
          </View>
        </View>
      ) : (
        <Note text={emptyText(chain() !== null, chainNote())} />
      )}
    </View>
  );
}

/** Same source as the 主力合约 board; the catalog flag alone misses most commodity months. */
const isMain = computed(() => {
  const symbol = klineSymbol();
  if (!symbol) return false;
  try {
    return Core.mainFuturesContracts(200).some((row) => row.symbol === symbol);
  } catch {
    return false;
  }
});

const quote = computed(() => {
  liveQuoteTick();
  const symbol = klineSymbol();
  if (!symbol) return null;
  try {
    const row = Core.lookupContract(symbol);
    const digits = Math.max(0, Number(row.decimal) || 0);
    const last = Number(row.last);
    const base = Number(changeBase(row));
    const hasLast = Boolean(row.last) && last > 0;
    const hasChange = hasLast && base > 0;
    const change = last - base;
    return {
      name: row.name || symbol,
      code: symbolCode(row.symbol || symbol, row.market),
      main: row.isMainContract || isMain(),
      last: hasLast ? last.toFixed(digits) : "----",
      change: hasChange ? change.toFixed(digits) : "----",
      pct: hasChange ? `${((change / base) * 100).toFixed(2)}%` : "----",
      tone: !hasChange || change === 0 ? "text-[#f0f0f0]" : change > 0 ? "text-[#ff3232]" : "text-[#00dc00]",
    };
  } catch {
    return null;
  }
});

function QuoteTitle() {
  return (
    <View class="h-[53px] shrink-0 border-b pl-[2px]" style={{ borderColor: LINE }}>
      <View class="h-[29px] flex-row items-center">
        <Text class="w-[13px] self-start text-[12px] font-bold text-[#ff3232]">{quote()?.main ? "M" : ""}</Text>
        <Text class="truncate text-[21px] text-[#dcdc0a]">{`${quote()?.name ?? "----"}  ${quote()?.code ?? ""}`}</Text>
      </View>
      <View class="h-[23px] flex-row items-center gap-[10px]">
        <Text class={`text-[19px] ${quote()?.tone ?? "text-[#f0f0f0]"}`}>{quote()?.last ?? "----"}</Text>
        <Text class={`text-[14px] ${quote()?.tone ?? "text-[#f0f0f0]"}`}>{quote()?.change ?? "----"}</Text>
        <Text class={`text-[14px] ${quote()?.tone ?? "text-[#f0f0f0]"}`}>{quote()?.pct ?? "----"}</Text>
      </View>
    </View>
  );
}

function drawGauge(cx: CanvasRenderingContext2D, size: CanvasSize) {
  const data = chain();
  if (!data?.hasConsensus) return;
  const x = size.width / 2;
  const y = 122;
  const radius = 92;
  const steps = 60;
  const point = (t: number) => ({ x: x - Math.cos(Math.PI * t) * radius, y: y - Math.sin(Math.PI * t) * radius });
  for (const end of [0, 1]) {
    cx.beginPath();
    cx.arc(point(end).x, point(end).y, 8, 0, Math.PI * 2);
    cx.fillStyle = consensusColor(end);
    cx.fill();
  }
  cx.lineWidth = 16;
  cx.lineCap = "butt";
  for (let i = 0; i < steps; i++) {
    cx.beginPath();
    cx.arc(x, y, radius, Math.PI * (1 + i / steps), Math.PI * (1 + Math.min(1, (i + 1.3) / steps)));
    cx.strokeStyle = consensusColor((i + 0.5) / steps);
    cx.stroke();
  }
  const t = Math.min(1, Math.max(0, (data.consensus + 100) / 200));
  cx.beginPath();
  cx.arc(point(t).x, point(t).y, 8, 0, Math.PI * 2);
  cx.fillStyle = consensusColor(t);
  cx.fill();
  cx.lineWidth = 2.5;
  cx.strokeStyle = "#f0f0f0";
  cx.stroke();
  cx.textAlign = "center";
  cx.textBaseline = "middle";
  cx.fillStyle = "#cccccc";
  cx.font = `13px ${FONT}`;
  cx.fillText("0", x, y - 67);
  cx.fillText("-100", x - radius, y + 25);
  cx.fillText("100", x + radius, y + 25);
  cx.fillStyle = consensusColor(t);
  cx.font = `bold 22px ${FONT}`;
  cx.fillText(data.consensus.toFixed(2), x, y - 6);
}

function ConsensusPanel() {
  return (
    <View class="h-[328px] shrink-0">
      <Text class="px-[10px] pt-[6px] text-[14px] font-bold text-[#cccccc]">一致性预期</Text>
      {chain()?.hasConsensus ? (
        <View>
          <Canvas class="h-[182px] w-full" accessibilityLabel="一致性预期" draw={drawGauge} />
          <View class="h-[28px] flex-row items-center justify-around bg-[#141618] px-[8px]">
            <Text class="text-[14px] text-[#ff3232]">{`看多 ${chain()?.bullish ?? 0}家`}</Text>
            <Text class="text-[14px] text-[#11a146]">{`看空 ${chain()?.bearish ?? 0}家`}</Text>
            <Text class="text-[14px] text-[#fe861b]">{`震荡 ${chain()?.neutral ?? 0}家`}</Text>
          </View>
          <View class="px-[10px] pt-[22px]">
            <Text class="truncate text-[14px] text-[#afaeae]" style={{ lineHeight: 23 }}>正区间：数值越大，市场看多情绪越强</Text>
            <Text class="truncate text-[14px] text-[#afaeae]" style={{ lineHeight: 23 }}>负区间：数值越小，市场看空情绪越强</Text>
          </View>
        </View>
      ) : (
        <Note text={emptyText(chain() !== null, chainNote())} />
      )}
    </View>
  );
}

function EventsPanel() {
  return (
    <View class="min-h-0 flex-1 flex-col">
      <View class="h-[25px] shrink-0 flex-row items-center justify-between bg-[#1a1c21] px-[10px]">
        <Text class="text-[14px] font-bold text-[#cccccc]">事件库</Text>
        <View
          class="h-[25px] w-[25px] items-center justify-center"
          accessibilityLabel={eventsExpanded() ? "收起事件库" : "展开事件库"}
          onPress={() => eventsExpanded.set(!eventsExpanded())}
        >
          <Text class="text-[18px] text-[#cccccc]">{eventsExpanded() ? "−" : "+"}</Text>
        </View>
      </View>
      {events()?.length ? (
        <Scroll class="min-h-0 flex-1">
          <View class="gap-[8px] px-[10px] py-[6px]">
            {(events() ?? []).map((row) => (
              <View>
                <Text class="text-[14px] text-[#afaeae]" style={{ lineHeight: 19 }}>{newsDate(row.time)}</Text>
                <Text class="text-[14px] text-[#afaeae]" style={{ lineHeight: 19 }}>{row.title}</Text>
              </View>
            ))}
          </View>
        </Scroll>
      ) : (
        <Note text={emptyText(events() !== null, eventsNote())} />
      )}
    </View>
  );
}

function IndicatorRow(props: { label: string; value: string }) {
  return (
    <View class="h-[20px] flex-row items-center justify-between">
      <Text class="text-[14px] text-[#afaeae]">{props.label}</Text>
      <Text class="text-[14px] text-[#e6e6e6]">{props.value}</Text>
    </View>
  );
}

function ProfilePanel() {
  return (
    <View class="min-h-0 w-[272px] shrink-0 flex-col">
      <View class="h-[227px] shrink-0 border-b" style={{ borderColor: LINE }}>
        <Text class="px-[10px] pt-[4px] text-[14px] font-bold text-[#cccccc]">品种资料</Text>
        {chain()?.profile ? (
          <Scroll class="min-h-0 flex-1">
            <Text class="px-[10px] pb-[4px] text-[14px] text-[#aaaaaa]" style={{ lineHeight: 19 }}>{`\u3000\u3000${chain()?.profile.trim() ?? ""}`}</Text>
          </Scroll>
        ) : (
          <Note text={emptyText(chain() !== null, chainNote())} />
        )}
      </View>
      {chain()?.indicators.length ? (
        <View class="min-h-0 flex-1 flex-col">
          <Text class="px-[10px] pt-[2px] text-right text-[14px] text-[#afaeae]">{`数据日期：${newsDate(chain()?.indicatorTime ?? "")}`}</Text>
          <Scroll class="min-h-0 flex-1">
            <View>
              {(chain()?.indicators ?? []).map((item) => (
                <View class="border-b border-[#23262a] px-[10px] pb-[3px] pt-[1px]">
                  <Text class="text-[14px] font-bold text-[#cccccc]" style={{ lineHeight: 21 }}>{item.name}</Text>
                  {item.previous ? <IndicatorRow label="上期" value={item.previous} /> : null}
                  {item.current ? <IndicatorRow label="本期" value={item.current} /> : null}
                  {item.change ? <IndicatorRow label="变化" value={item.change} /> : null}
                </View>
              ))}
            </View>
          </Scroll>
        </View>
      ) : (
        <Note text={emptyText(chain() !== null, chainNote())} />
      )}
    </View>
  );
}

/** 资讯链页：跟随当前 K 线合约，数据全部来自 8213 资讯服务器。 */
export function NewsWorkbench() {
  effect(() => {
    klineSymbol();
    void Promise.resolve().then(syncChain);
  });
  effect(() => {
    const timer = setInterval(syncChain, 1000);
    return () => clearInterval(timer);
  });
  return (
    <View class="min-h-0 min-w-0 flex-1 flex-row bg-[#000000]">
      <View class="min-h-0 min-w-0 flex-1 flex-col">
        <NewsList />
        <SeatPanel />
      </View>
      <View class="min-h-0 w-[545px] shrink-0 flex-col border-l" style={{ borderColor: LINE }}>
        <QuoteTitle />
        <View class="min-h-0 flex-1 flex-row">
          <View class="min-h-0 w-[272px] shrink-0 flex-col border-r" style={{ borderColor: LINE }}>
            {eventsExpanded() ? null : <ConsensusPanel />}
            <EventsPanel />
          </View>
          <ProfilePanel />
        </View>
      </View>
    </View>
  );
}

export function ArticleBody() {
  return (
    <View class="min-h-0 flex-1 bg-[#ffffff]">
      {!article() ? (
        <View class="p-6"><Text class="text-[15px] text-[#333333]">{articleNote()}</Text></View>
      ) : articlePlain() ? (
        <Scroll class="min-h-0 flex-1">
          <View class="gap-3 p-6">
            <Text class="text-center text-[20px] font-bold text-[#111111]">{article()?.title ?? ""}</Text>
            <Text class="text-[15px] text-[#222222]" style={{ lineHeight: 26 }}>{htmlToText(article()?.body ?? "")}</Text>
          </View>
        </Scroll>
      ) : (
        <WebView
          class="min-h-0 flex-1"
          html={articleDocument(article()?.title ?? "", article()?.time ?? "", article()?.body ?? "")}
          javaScriptEnabled={false}
          incognito
          allowNavigation={[]}
          onError={() => articlePlain.set(true)}
        />
      )}
    </View>
  );
}

/** Mounted once by the app shell so any page can open an article. */
export function NewsWindows() {
  return (
    <>
      {articleOpen() ? (
        <Window
          id="news-article"
          title={tr("QuantFalcon资讯")}
          defaultSize={{ width: 842, height: 885 }}
          closeOnEscape
          onOpenChange={(event) => {
            if (event.open) return;
            articleSequence++;
            articleOpen.set(false);
          }}
        >
          <ArticleBody />
        </Window>
      ) : null}
    </>
  );
}

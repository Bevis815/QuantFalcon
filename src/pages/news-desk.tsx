// SPDX-License-Identifier: GPL-3.0-only
import { computed, effect, Scroll, signal, View } from "nsh";
import { Text } from "../ui/localized";
import { Menu, MenuItem } from "nsh/base";
import { Core, type NewsItemDto } from "quantfalcon-native";
import { filterNews, NEWS_DESKS, newsTime } from "./news-desk-data";
import { ArticleBody, clearArticle, ensureLogin, newsServerNote, openArticle } from "./news-workbench";
import { Input } from "../ui/input";
import { setNotice } from "./trade-store";

const ROWS = 300;
const PUSH_MS = 2000;
const SEARCH_MS = 60_000;
const RETRY_MS = 15_000;

const desk = signal("");
const tab = signal("");
const all = signal<NewsItemDto[] | null>(null);
const note = signal("");
const draft = signal("");
const keyword = signal("");
const byClass = signal(false);
const selected = signal("");
const favorites = signal<NewsItemDto[]>([]);
const showFavorites = signal(false);
let nextAt = 0;
let favoritesLoaded = false;

export const newsDeskName = () => desk();
export const newsDeskTitle = () => (desk() === "最新公告信息" ? "公告" : desk() === "24小时实时资讯" ? "资讯" : desk());

const classNames = computed(() => {
  const names = new Map<number, string>();
  try {
    for (const line of Core.newsClasses()) {
      const at = line.indexOf(" ");
      names.set(Number(line.slice(0, at)), line.slice(at + 1).trim());
    }
  } catch {
    // Without newsclass.ini the rows show their class number.
  }
  return names;
});
const className = (kind: number) => classNames().get(kind) ?? String(kind);

async function loadFavorites() {
  if (favoritesLoaded) return;
  favoritesLoaded = true;
  try {
    const text = await Core.loadSetting("news_favorites");
    if (text) favorites.set(JSON.parse(text) as NewsItemDto[]);
  } catch {
    favorites.set([]);
  }
}

function toggleFavorite(row: NewsItemDto) {
  const has = favorites().some((item) => item.id === row.id);
  favorites.set(has ? favorites().filter((item) => item.id !== row.id) : [row, ...favorites()]);
  void Core.saveSetting("news_favorites", JSON.stringify(favorites())).catch((error) => setNotice(String(error)));
}

async function refresh() {
  const name = desk();
  const source = NEWS_DESKS[name];
  if (!source) return;
  try {
    if (!ensureLogin()) {
      note.set(newsServerNote());
      return;
    }
    if (Date.now() < nextAt) return;
    nextAt = Date.now() + (source.search ? SEARCH_MS : PUSH_MS);
    const rows = source.search ? await Core.newsSearch(source.search) : Core.newsPushed(0);
    if (desk() !== name) return;
    const old = all();
    if (!old || old.length !== rows.length || old.some((row, i) => row.id !== rows[i].id)) all.set(rows);
    note.set("暂无内容");
  } catch (error) {
    if (desk() !== name) return;
    nextAt = Date.now() + RETRY_MS;
    note.set(String(error));
  }
}

/** Shows one list page of the 资讯 menu; `text` fills its search box. */
export function showNewsDesk(name: string, text = "") {
  if (desk() !== name) {
    desk.set(name);
    all.set(null);
  }
  tab.set(NEWS_DESKS[name]?.tabs[0]?.label ?? "");
  draft.set(text);
  keyword.set(text);
  showFavorites.set(false);
  selected.set("");
  note.set("");
  nextAt = 0;
  clearArticle();
  void loadFavorites();
  void refresh();
}

const rows = computed(() => {
  const source = NEWS_DESKS[desk()];
  if (!source) return [];
  const list = showFavorites()
    ? favorites()
    : filterNews(all() ?? [], source.tabs.find((item) => item.label === tab())?.accept ?? (() => false), className, keyword()).slice(0, ROWS);
  return byClass() ? [...list].sort((a, b) => a.kind - b.kind || Number(b.time) - Number(a.time)) : list;
});

function DeskButton(props: { label: string; active?: boolean; onPress: () => void }) {
  return (
    <View
      class={`h-[26px] shrink-0 items-center justify-center border px-3 hover:bg-[#23262a] ${props.active ? "border-[#8a8a00]" : "border-[#5a5d61]"}`}
      accessibilityLabel={props.label}
      onPress={props.onPress}
    >
      <Text class="text-[13px] text-[#cfcfcf]">{props.label}</Text>
    </View>
  );
}

export function NewsDesk() {
  effect(() => {
    const timer = setInterval(() => void refresh(), 1000);
    return () => clearInterval(timer);
  });
  const source = () => NEWS_DESKS[desk()];
  const search = () => {
    showFavorites.set(false);
    keyword.set(draft());
  };
  return (
    <View class="min-h-0 min-w-0 flex-1 bg-[#000000]" accessibilityLabel={`${newsDeskTitle()}页`}>
      {(source()?.tabs.length ?? 0) > 1 ? (
        <Scroll horizontal class="h-[36px] shrink-0 border-b border-[#23262a]" scrollbar={false}>
          <View class="flex-row items-center pl-3">
            {(source()?.tabs ?? []).map((item) => (
              <View
                class={`h-[35px] shrink-0 justify-center border-b-2 px-[13px] ${tab() === item.label && !showFavorites() ? "border-[#d8d800]" : "border-transparent"}`}
                accessibilityLabel={`资讯分类${item.label}`}
                onPress={() => {
                  showFavorites.set(false);
                  tab.set(item.label);
                }}
              >
                <Text class={`text-[14px] ${tab() === item.label && !showFavorites() ? "text-[#d8d800]" : "text-[#cfcfcf]"}`}>{item.label}</Text>
              </View>
            ))}
          </View>
        </Scroll>
      ) : null}
      <View class="h-[42px] shrink-0 flex-row items-center gap-3 border-b border-[#23262a] px-4">
        <View class="w-[250px] shrink-0 flex-row">
          <Input plain value={draft()} placeholder={source()?.hint} accessibilityLabel="资讯检索" onChange={(value) => draft.set(value)} />
          {source()?.choices.length ? (
            <Menu
              align="end"
              trigger={
                <View class="h-7 w-[20px] items-center justify-center border border-[#808080] bg-white" accessibilityLabel="选择关键字">
                  <Text class="text-[9px] text-[#404040]">▼</Text>
                </View>
              }
              popupClass="min-w-[250px] border border-[#808080] bg-white"
            >
              <>
                {(source()?.choices ?? []).map((choice) => (
                  <MenuItem class="px-2 py-1 hover:bg-[#cce4f7]" onSelect={() => { draft.set(choice); search(); }}>
                    <Text class="text-[13px] text-black">{choice}</Text>
                  </MenuItem>
                ))}
              </>
            </Menu>
          ) : null}
        </View>
        <DeskButton label="检索" onPress={search} />
        <View class="flex-1" />
        <DeskButton label="收藏夹" active={showFavorites()} onPress={() => showFavorites.set(!showFavorites())} />
        <DeskButton label="按时间排序" active={!byClass()} onPress={() => byClass.set(false)} />
        <DeskButton label="按类别排序" active={byClass()} onPress={() => byClass.set(true)} />
      </View>
      <View class="min-h-0 flex-1 flex-row">
        <View class="min-h-0 border-r border-[#23262a]" style={{ width: "46%" }}>
          {rows().length ? (
            <Scroll class="min-h-0 flex-1">
              <View class="py-1">
                {rows().map((row) => (
                  <View
                    class={`h-[42px] shrink-0 flex-row items-center px-4 hover:bg-[#15181b] ${selected() === row.id ? "bg-[#1c2024]" : ""}`}
                    accessibilityLabel={`资讯 ${row.id}`}
                    onPress={(event) => {
                      if (event.clickCount === 2) {
                        void openArticle(row.id);
                        return;
                      }
                      selected.set(row.id);
                      void openArticle(row.id, false);
                    }}
                  >
                    <View class="w-[130px] shrink-0">
                      <Text class="truncate text-[14px] text-[#d8d8d8]">{className(row.kind)}</Text>
                      <Text class="text-[11px] text-[#7d7d7d]">{newsTime(row.time, Date.now() / 1000)}</Text>
                    </View>
                    <Text class={`truncate min-w-0 flex-1 text-[14px] ${selected() === row.id ? "text-[#dcdc0a]" : row.colour === 2 ? "text-[#ed4b4c]" : "text-[#d8d8d8]"}`}>{row.title}</Text>
                    <Text
                      class={`shrink-0 px-2 text-[15px] ${favorites().some((item) => item.id === row.id) ? "text-[#e0a24a]" : "text-[#55595e] hover:text-[#cfcfcf]"}`}
                      accessibilityLabel={`收藏 ${row.id}`}
                      onPress={() => toggleFavorite(row)}
                    >
                      {favorites().some((item) => item.id === row.id) ? "★" : "☆"}
                    </Text>
                  </View>
                ))}
              </View>
            </Scroll>
          ) : (
            <Text class="px-4 py-3 text-[14px] text-[#808080]">{showFavorites() ? "收藏夹为空" : all() ? "暂无内容" : note() || "正在读取…"}</Text>
          )}
        </View>
        <View class="min-h-0 min-w-0 flex-1">{selected() ? <ArticleBody /> : null}</View>
      </View>
    </View>
  );
}

const reviewTab = signal("收盘评论");
const GUIDE_TABS: Record<string, (row: NewsItemDto) => boolean> = {
  收盘评论: (row) => className(row.kind).includes("评论"),
  公告: (row) => row.kind === 136 || row.kind === 139,
  研报: (row) => row.kind === 66,
};

function GuideList(props: { rows: NewsItemDto[] }) {
  return props.rows.length ? (
    <Scroll class="min-h-0 flex-1">
      <View>
        {props.rows.map((row) => (
          <View class="h-[28px] shrink-0 flex-row items-center gap-3 px-5 hover:bg-[#2c2f34]" accessibilityLabel={`导读 ${row.id}`} onPress={() => void openArticle(row.id)}>
            <Text class="shrink-0 text-[13px] text-[#cfcfcf]">{`•  ${newsTime(row.time, Date.now() / 1000)}`}</Text>
            <Text class="truncate min-w-0 flex-1 text-[13px] text-[#cfcfcf]">{row.title}</Text>
          </View>
        ))}
      </View>
    </Scroll>
  ) : (
    <Text class="px-5 py-2 text-[13px] text-[#808080]">{all() ? "暂无内容" : note() || "正在读取…"}</Text>
  );
}

export function NewsGuide() {
  effect(() => {
    const timer = setInterval(() => void refresh(), 1000);
    return () => clearInterval(timer);
  });
  const important = computed(() => (all() ?? []).filter((row) => row.kind === 242 || row.colour === 2).slice(0, 60));
  const reviews = computed(() => (all() ?? []).filter(GUIDE_TABS[reviewTab()]).slice(0, 60));
  return (
    <View class="min-h-0 min-w-0 flex-1 gap-2 bg-[#17181b] p-2" accessibilityLabel="小编导读页">
      <View class="min-h-0 flex-1 flex-row gap-2">
        <View class="min-h-0 min-w-0 flex-1 bg-[#23252a] pb-2">
          <Text class="px-4 py-3 text-[15px] font-bold text-[#ff4040]">重要资讯</Text>
          <GuideList rows={important()} />
        </View>
        <View class="min-h-0 min-w-0 flex-1 bg-[#23252a] pb-2">
          <View class="flex-row gap-5 px-4 py-3">
            {Object.keys(GUIDE_TABS).map((item) => (
              <Text
                class={`text-[15px] ${reviewTab() === item ? "font-bold text-[#ff4040]" : "text-[#b8b8b8]"}`}
                accessibilityLabel={`导读${item}`}
                onPress={() => reviewTab.set(item)}
              >
                {item}
              </Text>
            ))}
          </View>
          <GuideList rows={reviews()} />
        </View>
      </View>
      <View class="h-[160px] shrink-0 bg-[#23252a]">
        <Text class="px-4 py-3 text-[15px] font-bold text-[#ff4040]">市场表现</Text>
        <Text class="px-5 text-[13px] text-[#808080]">暂无内容：板块资金流向数据暂不可用。</Text>
      </View>
    </View>
  );
}

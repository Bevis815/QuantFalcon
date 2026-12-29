// SPDX-License-Identifier: GPL-3.0-only
import { localSetting, localNavigation } from "../local-settings";
import { signal, View, WebView } from "nsh";
import { Text } from "../ui/localized";
import { Core } from "quantfalcon-native";
import { Button } from "../ui/button";
import { answerPage, BRIDGE_SCRIPT } from "./page-bridge";

export const WEB_PAGES: Record<string, string> = {
  经济数据日程表: localSetting("URL_14"),
  分析师日历: localSetting("URL_15"),
  持仓龙虎榜: localSetting("URL_16"),
};

const RETRIES = 3;
const RENEW_CHECK_MS = 3000;
const title = signal("");
const loadError = signal("");
let retries = 0;
let page: { injectJavaScript(script: string): void } | null = null;
let renewals = 0;

export const webPageTitle = () => title();

export function showWebPage(name: string) {
  retries = 0;
  loadError.set("");
  title.set(name);
}

function onLoadError(message: string) {
  loadError.set(message);
  if (retries >= RETRIES) return;
  retries++;
  // Clearing the error mounts a new web view, which loads the page again.
  setTimeout(() => loadError.set(""), 1500);
}

/** The server announces changed calendar values; the page then asks for them again. */
setInterval(() => {
  const count = Core.calendarRenewals();
  if (count === renewals) return;
  renewals = count;
  page?.injectJavaScript("window.__quantfalcon && window.__quantfalcon.renew()");
}, RENEW_CHECK_MS);

export function WebWorkbench() {
  return (
    <View class="min-h-0 min-w-0 flex-1 bg-[#1b1d20]" accessibilityLabel={`${title()}页`}>
      {loadError() ? (
        <View class="min-h-0 flex-1 items-center justify-center gap-3">
          <Text class="text-[14px] text-[#afaeae]">{`${title()}加载失败：${loadError()}`}</Text>
          <Button
            label="重新加载"
            size="sm"
            onPress={() => {
              retries = 0;
              loadError.set("");
            }}
          />
        </View>
      ) : (
        [title()].map((name) =>
          WEB_PAGES[name] ? (
            <WebView
              class="min-h-0 flex-1"
              src={WEB_PAGES[name]}
              allowNavigation={localNavigation()}
              ref={(ref) => { page = ref; }}
              injectedJavaScriptBeforeContentLoaded={BRIDGE_SCRIPT}
              onMessage={({ data }) => {
                void answerPage(data, name === "分析师日历", (script) => page?.injectJavaScript(script));
              }}
              onLoad={() => {
                retries = 0;
              }}
              onError={(event) => onLoadError([event.message, event.code].filter(Boolean).join(" "))}
            />
          ) : null,
        )
      )}
    </View>
  );
}

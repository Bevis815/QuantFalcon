// SPDX-License-Identifier: GPL-3.0-only
import { localNavigation } from "../local-settings";
import { computed, signal, View, WebView } from "nsh";
import { Text } from "../ui/localized";
import { Core } from "quantfalcon-native";
import { klineSymbol } from "../store";
import { Button } from "../ui/button";

const RETRIES = 3;
const loadError = signal("");
let retries = 0;

/** Clearing the error mounts a new web view, which loads the page again. */
function reload() {
  loadError.set("");
}

function onLoadError(message: string) {
  loadError.set(message);
  if (retries >= RETRIES) return;
  retries++;
  setTimeout(reload, 1500);
}

const page = computed(() => {
  const symbol = klineSymbol();
  if (!symbol) return { url: "", note: "未选择合约" };
  try {
    return { url: Core.f10Url(symbol), note: "" };
  } catch (error) {
    return { url: "", note: String(error) };
  }
});

function Notice(props: { text: string; retry?: boolean }) {
  return (
    <View class="min-h-0 flex-1 items-center justify-center gap-3 bg-[#17181b]">
      <Text class="text-[14px] text-[#afaeae]">{props.text}</Text>
      {props.retry ? (
        <Button
          label="重新加载"
          size="sm"
          onPress={() => {
            retries = 0;
            reload();
          }}
        />
      ) : null}
    </View>
  );
}

export function F10Workbench() {
  return (
    <View class="min-h-0 min-w-0 flex-1 bg-[#17181b]" accessibilityLabel="F10资料页">
      {!page().url ? (
        <Notice text={page().note} />
      ) : loadError() ? (
        <Notice text={`F10 资料加载失败：${loadError()}`} retry />
      ) : (
        <WebView
          class="min-h-0 flex-1"
          src={page().url}
          allowNavigation={localNavigation()}
          onLoad={() => {
            retries = 0;
          }}
          onError={(event) => onLoadError([event.message, event.code].filter(Boolean).join(" "))}
        />
      )}
    </View>
  );
}

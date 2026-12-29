// SPDX-License-Identifier: GPL-3.0-only
import { View } from "nsh";
import { Text } from "../ui/localized";
import { signal } from "nsh";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Core } from "quantfalcon-native";
import { notice, setNotice } from "./trade-store";
import { quoteRows, symbolDraft } from "../store";

const account = signal("paper-demo");
const password = signal("");
const dynamicCode = signal("");
const book = signal<"期货户" | "外盘户">("期货户");
const quantity = signal("1");
const price = signal("");
const side = signal("买");
const offset = signal("开仓");

export function TradeWorkbench() {
  return (
    <View class="min-h-0 flex-1 bg-background">
      <View class="flex-row flex-wrap items-center gap-2 border-b border-border px-3 py-1">
        <Text class="text-xs text-warn">默认模拟环境</Text>
        <Text class="flex-1 text-xs text-muted-foreground">{notice()}</Text>
      </View>
      <View class="gap-2 px-3 py-2">
        <Text class="text-sm text-foreground">一键通 下单系统</Text>
        <View class="flex-row flex-wrap gap-2">
          <Button label="期货户" size="sm" variant="ghost" selected={book() === "期货户"} onPress={() => book.set("期货户")} />
          <Button label="外盘户" size="sm" variant="ghost" selected={book() === "外盘户"} onPress={() => book.set("外盘户")} />
        </View>
        <View class="flex-row items-center gap-2">
          <Text class="w-20 text-sm text-foreground">交易账号</Text>
          <Input value={account()} accessibilityLabel="交易账号" onChange={(value) => account.set(value)} />
        </View>
        <View class="flex-row items-center gap-2">
          <Text class="w-20 text-sm text-foreground">交易密码</Text>
          <Input value={password()} accessibilityLabel="交易密码" onChange={(value) => password.set(value)} />
        </View>
        <View class="flex-row items-center gap-2">
          <Text class="w-20 text-sm text-foreground">动态口令</Text>
          <Input value={dynamicCode()} accessibilityLabel="动态口令" onChange={(value) => dynamicCode.set(value)} />
        </View>
        <Text class="text-sm text-foreground">交易委托</Text>
        <View class="flex-row flex-wrap items-center gap-2">
          <Button label="登录" size="sm" onPress={() => {
            try {
              Core.loginLive(account());
            } catch (error) {
              setNotice(String(error));
            }
          }} />
          <Button label="模拟登录" size="sm" onPress={() => {
            try {
              Core.loginPaper(account());
              setNotice("模拟登录完成");
            } catch (error) {
              setNotice(String(error));
            }
          }} />
          <Button label="提交委托" size="sm" onPress={() => {
            const symbol = quoteRows()[0]?.symbol || symbolDraft();
            const qty = Number(quantity());
            try {
              Core.placeOrderTicket(symbol, side(), offset(), qty, price());
              setNotice("委托已提交");
            } catch (error) {
              setNotice(String(error));
            }
          }} />
          <Button label="查询资金" size="sm" variant="secondary" onPress={() => {
            try {
              Core.funds();
            } catch (error) {
              setNotice(String(error));
            }
          }} />
          <Button label="实盘登录" size="sm" variant="secondary" onPress={() => {
            try {
              Core.loginLive(account());
            } catch (error) {
              setNotice(String(error));
            }
          }} />
        </View>
        <View class="flex-row flex-wrap items-center gap-2">
          <Button label="买" size="sm" variant="ghost" selected={side() === "买"} onPress={() => side.set("买")} />
          <Button label="卖" size="sm" variant="ghost" selected={side() === "卖"} onPress={() => side.set("卖")} />
          <Button label="开仓" size="sm" variant="ghost" selected={offset() === "开仓"} onPress={() => offset.set("开仓")} />
          <Button label="平仓" size="sm" variant="ghost" selected={offset() === "平仓"} onPress={() => offset.set("平仓")} />
          <Button label="平今" size="sm" variant="ghost" selected={offset() === "平今"} onPress={() => offset.set("平今")} />
        </View>
        <View class="flex-row items-center gap-2">
          <Input value={quantity()} accessibilityLabel="委托数量" placeholder="数量" onChange={(value) => quantity.set(value)} />
          <Input value={price()} accessibilityLabel="委托价格" placeholder="限价，留空为未指定" onChange={(value) => price.set(value)} />
        </View>
        <View class="flex-row flex-wrap gap-2">
          <Button label="撤单" size="sm" variant="secondary" onPress={() => {
            try {
              Core.cancelOrder();
            } catch (error) {
              setNotice(String(error));
            }
          }} />
          <Button label="查询持仓" size="sm" variant="secondary" onPress={() => {
            try {
              Core.positions();
            } catch (error) {
              setNotice(String(error));
            }
          }} />
        </View>
        <Text class="text-sm text-muted-foreground">
          真实交易默认关闭。未接入正式授权柜台前，下单、撤单、持仓和资金查询保持失败关闭，不显示模拟资金或成交。密码和动态口令不会发往柜台。
        </Text>
      </View>
    </View>
  );
}

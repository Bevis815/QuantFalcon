// SPDX-License-Identifier: GPL-3.0-only
import { Canvas as BaseCanvas, Text as BaseText, type CanvasProps, type CanvasRenderingContext2D, type JSX, type TextProps } from "nsh";
import { language, tr } from "../i18n";

function localized(value: any): any {
  if (typeof value === "string") return tr(value);
  if (typeof value === "function") return () => localized(value());
  if (Array.isArray(value)) {
    const parts = value.map((part) => (typeof part === "function" ? undefined : part));
    if (value.length > 1 && parts.every((part) => typeof part === "string" || typeof part === "number")) {
      const joined = parts.join("");
      if (language() !== "zh-CN") {
        const translated = tr(joined);
        if (translated !== joined) return translated;
      }
    }
    return value.map(localized);
  }
  return value;
}

export function Text(props: TextProps & { raw?: boolean }): JSX.Element {
  const forwarded = new Proxy(props, {
    get(target, key) {
      if (key === "children") {
        if (target.raw) return target.children;
        return () => localized(target.children);
      }
      if (key === "raw") return undefined;
      return Reflect.get(target, key);
    },
  });
  return BaseText(forwarded);
}

export function Canvas(props: CanvasProps): JSX.Element {
  const forwarded = new Proxy(props, {
    get(target, key) {
      if (key === "draw") {
        return (cx: CanvasRenderingContext2D, size: Parameters<CanvasProps["draw"]>[1]) => {
          language();
          const methods = new Map<string | symbol, unknown>();
          const context = new Proxy(cx, {
            get(ctx, name) {
              if (methods.has(name)) return methods.get(name);
              const value = Reflect.get(ctx, name, ctx);
              if (typeof value !== "function") return value;
              const bound =
                name === "fillText" || name === "strokeText" || name === "measureText"
                  ? (text: string, ...rest: any[]) => value.call(ctx, tr(text), ...rest)
                  : value.bind(ctx);
              methods.set(name, bound);
              return bound;
            },
            set(ctx, name, value) {
              return Reflect.set(ctx, name, value, ctx);
            },
          });
          return target.draw(context, size);
        };
      }
      return Reflect.get(target, key);
    },
  });
  return BaseCanvas(forwarded);
}

// SPDX-License-Identifier: GPL-3.0-only
import { localSetting } from "../local-settings";
/** Answers for the client object the QuantFalcon pages ask their host program. */
import { Core } from "quantfalcon-native";
import { articleDocument } from "./news-format";
import { newsReady } from "./news-workbench";

/**
 * Runs before the page's own scripts. Requests that only concern the page are
 * answered here; the others go to `answerPage` as `{id, method, param}`.
 */
export const BRIDGE_SCRIPT = `(() => {
  const waiting = new Map();
  const renewals = [];
  let count = 0;
  const recent = { selectVariety: "variety", selectCompany: "company", selectOption: "option" };
  const read = (kind) => { try { return JSON.parse(localStorage.getItem("${localSetting("BRIDGE_RECENT_PREFIX")}" + kind)) || []; } catch { return []; } };
  const remember = (kind, item) => {
    const rows = [item, ...read(kind).filter((row) => row.gname !== item.gname)].slice(0, 5);
    try { localStorage.setItem("${localSetting("BRIDGE_RECENT_PREFIX")}" + kind, JSON.stringify(rows)); } catch {}
  };
  const local = {
    theme: () => ({ theme: "black" }),
    GetDPI: () => ({ dpi: Math.round(96 * devicePixelRatio) }),
    ready: () => ({}),
    checkIsOptionReady: () => ({ ready: true }),
    recentVarietyList: () => ({ variety: read("variety") }),
    recentCompanyList: () => ({ company: read("company") }),
    recentOptionList: () => ({ option: read("option") }),
  };
  const remote = ["getPreviewList", "getSubscribeList", "inquiryCase", "getHistoryData", "FTNEWSLIST", "FTNEWSDETAIL"];
  window.__quantfalcon = {
    reply(id, value) { const call = waiting.get(id); waiting.delete(id); if (call) call(value); },
    renew() { renewals.forEach((call) => call({ renew: 1 })); },
    article(html) { const frame = document.querySelector("iframe.detail-iframe"); if (frame) frame.srcdoc = html; },
  };
  window["${localSetting("BRIDGE_OBJECT")}"] = {
    exec({ method, params, callback }) {
      const name = String(method).split("_")[0];
      const param = (params && params[0]) || {};
      const call = callback || (() => {});
      if (name === "previewRenew") { renewals.push(call); return; }
      if (recent[name]) { remember(recent[name], param); setTimeout(() => call({}), 0); return; }
      if (local[name]) { setTimeout(() => call(local[name]()), 0); return; }
      if (!remote.includes(name)) return;
      const id = ++count;
      waiting.set(id, call);
      window.nsh.postMessage(JSON.stringify({ id, method: name, param }));
    },
  };
})();`;

interface PageRequest {
  id: number;
  method: string;
  param: Record<string, unknown>;
}

/** The report text sits on the background of the page around it. */
const DARK_ARTICLE = "<style>body{background:#23252b;color:#d8d8d8}body *{color:inherit!important;background:none!important}</style>";
/** The server leaves details of some analyst reports unanswered; the page then shows its own row. */
const DETAIL_WAIT_MS = 3000;
const FAILED = { status: false };

const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

async function answer({ method, param }: PageRequest, analyst: boolean, run: (script: string) => void): Promise<unknown> {
  const news = analyst || method.startsWith("FTNEWS");
  if (news && !(await newsReady())) return FAILED;
  if (method === "FTNEWSLIST") {
    const rows = await Core.newsReportList(Number(param.iReportID), Number(param.iStartNum), Number(param.iNum));
    return { list: rows.map((row) => ({ byNewsID: row.id, byTitle: row.title, Time: Number(row.time) * 1000 })) };
  }
  if (method === "FTNEWSDETAIL") {
    const article = await Core.newsFetchArticle(String(param.id));
    run(`window.__quantfalcon.article(${JSON.stringify(`${articleDocument(article.title, article.time, article.body)}${DARK_ARTICLE}`)})`);
    return { status: true };
  }
  const reply = Core.calendarRequest(method, JSON.stringify(param), analyst).then((json) => JSON.parse(json));
  return analyst && method === "inquiryCase" ? Promise.race([reply, sleep(DETAIL_WAIT_MS).then(() => FAILED)]) : reply;
}

/** Answers one message of the page; a request without data ends as `status: false`. */
export async function answerPage(data: string, analyst: boolean, run: (script: string) => void) {
  const request = JSON.parse(data) as PageRequest;
  let value: unknown = FAILED;
  try {
    value = await answer(request, analyst, run);
  } catch (error) {
    console.warn(`${request.method}: ${error}`);
  }
  run(`window.__quantfalcon.reply(${request.id}, ${JSON.stringify(value)})`);
}

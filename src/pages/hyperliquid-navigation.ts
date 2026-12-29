// SPDX-License-Identifier: GPL-3.0-only
type ContractRequest = { symbol: string; name: string };
type Handler = (request: ContractRequest) => void;

const handlers: Handler[] = [];
let pending: ContractRequest | null = null;

export function requestHyperliquidContract(symbol: string, name: string) {
  const request = { symbol, name };
  const active = handlers[handlers.length - 1];
  if (active) active(request);
  else pending = request;
}

export function takeHyperliquidContract(): ContractRequest | null {
  const request = pending;
  pending = null;
  return request;
}

export function registerHyperliquidContractHandler(handler: Handler) {
  handlers.push(handler);
  return () => {
    const index = handlers.indexOf(handler);
    if (index >= 0) handlers.splice(index, 1);
  };
}

import { useCallback, useDeferredValue, useEffect, useMemo, useReducer, useState, type ReactNode } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import clsx from "clsx";
import { api, type Invoice, type InvoiceStatus } from "../api";
import { Button, Checkbox, EmptyState, Spinner, Tooltip } from "../ui";

type Sort = { key: keyof Pick<Invoice, "number" | "customer" | "total" | "dueAt">; direction: "asc" | "desc" };
type State = { selected: Set<string>; sort: Sort; status: InvoiceStatus | "all" };
type Action = { type: "toggle"; id: string } | { type: "toggleAll"; ids: string[] } | { type: "sort"; key: Sort["key"] } | { type: "status"; status: State["status"] } | { type: "clear" };

const currency = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" });

function reducer(state: State, action: Action): State {
  switch (action.type) {
    case "toggle": {
      const selected = new Set(state.selected);
      selected.has(action.id) ? selected.delete(action.id) : selected.add(action.id);
      return { ...state, selected };
    }
    case "toggleAll":
      return { ...state, selected: state.selected.size === action.ids.length ? new Set() : new Set(action.ids) };
    case "sort":
      return { ...state, sort: { key: action.key, direction: state.sort.key === action.key && state.sort.direction === "asc" ? "desc" : "asc" } };
    case "status":
      return { ...state, status: action.status, selected: new Set() };
    case "clear":
      return { ...state, selected: new Set() };
  }
}

export function InvoiceList({ accountId, search, actions }: { accountId: string; search: string; actions?: (invoice: Invoice) => ReactNode }) {
  const client = useQueryClient();
  const deferred = useDeferredValue(search);
  const [state, dispatch] = useReducer(reducer, { selected: new Set<string>(), sort: { key: "dueAt", direction: "asc" }, status: "all" });
  const [error, setError] = useState<string | null>(null);

  const { data: invoices = [], isLoading } = useQuery({ queryKey: ["invoices", accountId, state.status], queryFn: () => api.invoices.list(accountId, { status: state.status === "all" ? undefined : state.status }), staleTime: 30_000 });

  const markPaid = useMutation({
    mutationFn: (ids: string[]) => Promise.all(ids.map((id) => api.invoices.update(id, { status: "paid" }))),
    onSuccess: () => { dispatch({ type: "clear" }); return client.invalidateQueries({ queryKey: ["invoices", accountId] }); },
    onError: (e) => setError(e instanceof Error ? e.message : String(e)),
  });

  const rows = useMemo(() => {
    const needle = deferred.trim().toLowerCase();
    const filtered = needle ? invoices.filter((i) => i.number.toLowerCase().includes(needle) || i.customer.toLowerCase().includes(needle)) : invoices;
    const sign = state.sort.direction === "asc" ? 1 : -1;
    return [...filtered].sort((a, b) => (a[state.sort.key] > b[state.sort.key] ? sign : a[state.sort.key] < b[state.sort.key] ? -sign : 0));
  }, [invoices, deferred, state.sort]);

  useEffect(() => { if (error) { const timer = setTimeout(() => setError(null), 5000); return () => clearTimeout(timer); } }, [error]);

  const header = useCallback((key: Sort["key"], label: string) => (
    <th scope="col" aria-sort={state.sort.key === key ? (state.sort.direction === "asc" ? "ascending" : "descending") : "none"}>
      <button type="button" onClick={() => dispatch({ type: "sort", key })} className={clsx("sort", state.sort.key === key && "active")}>{label}</button>
    </th>
  ), [state.sort]);

  if (isLoading) return <Spinner label="Loading invoices" />;
  if (!rows.length) return <EmptyState title="No invoices" description={search ? <>Nothing matches <q>{search}</q>.</> : "Create your first invoice to get started."} />;

  return (
    <div className="invoice-list">
      {error && <div role="alert" className="error">{error}</div>}
      <div className="toolbar">
        <select value={state.status} onChange={(e) => dispatch({ type: "status", status: e.target.value as State["status"] })}>
          {(["all", "draft", "sent", "overdue", "paid"] as const).map((s) => <option key={s} value={s}>{s[0].toUpperCase() + s.slice(1)}</option>)}
        </select>
        {state.selected.size > 0 && <Button onClick={() => markPaid.mutate([...state.selected])} disabled={markPaid.isPending}>Mark {state.selected.size} as paid</Button>}
      </div>
      <table>
        <thead><tr>
          <th><Checkbox checked={state.selected.size === rows.length} indeterminate={state.selected.size > 0 && state.selected.size < rows.length} onChange={() => dispatch({ type: "toggleAll", ids: rows.map((r) => r.id) })} aria-label="Select all" /></th>
          {header("number", "Number")}{header("customer", "Customer")}{header("total", "Total")}{header("dueAt", "Due")}
          <th />
        </tr></thead>
        <tbody>
          {rows.map((invoice) => (
            <tr key={invoice.id} className={clsx(invoice.status, state.selected.has(invoice.id) && "selected")}>
              <td><Checkbox checked={state.selected.has(invoice.id)} onChange={() => dispatch({ type: "toggle", id: invoice.id })} aria-label={`Select ${invoice.number}`} /></td>
              <td><a href={`/invoices/${invoice.id}`}>{invoice.number}</a></td>
              <td>{invoice.customer}</td>
              <td className="numeric">{currency.format(invoice.total / 100)}</td>
              <td>{invoice.status === "overdue" ? <Tooltip content={`Due ${new Date(invoice.dueAt).toLocaleDateString()}`}><span className="overdue">Overdue</span></Tooltip> : new Date(invoice.dueAt).toLocaleDateString()}</td>
              <td>{actions?.(invoice)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { FolderReport } from "../bindings/FolderReport";
import { checkState, kindKey } from "../lib/folders";
import { formatNumber } from "../lib/format";
import { Icon } from "./Icon";

interface Props {
  folders: readonly FolderReport[];
  checked: ReadonlySet<number>;
  shownId: number | null;
  onShow: (id: number) => void;
  onToggle: (node: FolderReport) => void;
}

interface Flat {
  node: FolderReport;
  parent: number | null;
}

function ancestorsOf(folders: readonly FolderReport[], id: number | null): Set<number> {
  const out = new Set<number>();
  if (id === null) return out;
  const walk = (list: readonly FolderReport[], trail: number[]): boolean => {
    for (const f of list) {
      if (f.id === id) {
        for (const a of trail) out.add(a);
        out.add(f.id);
        return true;
      }
      if (walk(f.children, [...trail, f.id])) return true;
    }
    return false;
  };
  walk(folders, []);
  return out;
}

/** Pohon folder dengan pola ARIA tree dan roving tabindex (§4.3). */
export function FolderTree({ folders, checked, shownId, onShow, onToggle }: Props) {
  const { t, i18n } = useTranslation();
  const [expanded, setExpanded] = useState<Set<number>>(() => ancestorsOf(folders, shownId));
  const [focusId, setFocusId] = useState<number | null>(shownId ?? folders[0]?.id ?? null);
  const root = useRef<HTMLUListElement>(null);

  const visible = useMemo(() => {
    const out: Flat[] = [];
    const walk = (list: readonly FolderReport[], parent: number | null) => {
      for (const f of list) {
        out.push({ node: f, parent });
        if (expanded.has(f.id)) walk(f.children, f.id);
      }
    };
    walk(folders, null);
    return out;
  }, [folders, expanded]);

  const [pendingFocus, setPendingFocus] = useState<number | null>(null);
  useEffect(() => {
    if (pendingFocus === null) return;
    root.current?.querySelector<HTMLElement>(`[data-node-id="${pendingFocus}"]`)?.focus();
    setPendingFocus(null);
  }, [pendingFocus]);

  const moveTo = (id: number | undefined) => {
    if (id === undefined) return;
    setFocusId(id);
    setPendingFocus(id);
  };

  const setOpen = (id: number, open: boolean) =>
    setExpanded((prev) => {
      const next = new Set(prev);
      if (open) next.add(id);
      else next.delete(id);
      return next;
    });

  const onKeyDown = (e: React.KeyboardEvent<HTMLLIElement>, node: FolderReport) => {
    if (e.target !== e.currentTarget) return;
    const idx = visible.findIndex((v) => v.node.id === node.id);
    const hasKids = node.children.length > 0;
    switch (e.key) {
      case "ArrowDown":
        moveTo(visible[idx + 1]?.node.id);
        break;
      case "ArrowUp":
        moveTo(visible[idx - 1]?.node.id);
        break;
      case "Home":
        moveTo(visible[0]?.node.id);
        break;
      case "End":
        moveTo(visible[visible.length - 1]?.node.id);
        break;
      case "ArrowRight":
        if (hasKids && !expanded.has(node.id)) setOpen(node.id, true);
        else if (hasKids) moveTo(node.children[0]?.id);
        break;
      case "ArrowLeft":
        if (hasKids && expanded.has(node.id)) setOpen(node.id, false);
        else moveTo(visible[idx]?.parent ?? undefined);
        break;
      case "Enter":
        onShow(node.id);
        break;
      case " ":
        if (node.converted) onToggle(node);
        break;
      default:
        return;
    }
    e.preventDefault();
  };

  const renderList = (list: readonly FolderReport[], depth: number) =>
    list.map((node) => {
      const open = expanded.has(node.id);
      const hasKids = node.children.length > 0;
      const state = node.converted ? checkState(node, checked) : "unchecked";
      const unreadable = node.error !== null;
      return (
        <li
          key={node.id}
          role="treeitem"
          data-node-id={node.id}
          tabIndex={focusId === node.id ? 0 : -1}
          aria-expanded={hasKids ? open : undefined}
          aria-checked={node.converted ? (state === "mixed" ? "mixed" : state === "checked") : false}
          aria-disabled={node.converted ? undefined : true}
          aria-selected={shownId === node.id}
          onKeyDown={(e) => onKeyDown(e, node)}
          onFocus={(e) => {
            if (e.target === e.currentTarget) setFocusId(node.id);
          }}
        >
          <div
            className={`node${shownId === node.id ? " sel" : ""}${node.converted ? "" : " dis"}`}
            style={{ "--d": depth } as React.CSSProperties}
            onClick={() => {
              setFocusId(node.id);
              onShow(node.id);
            }}
          >
            {hasKids ? (
              <button
                type="button"
                className="tw twbtn"
                tabIndex={-1}
                aria-label={t(open ? "preview.tree.collapse" : "preview.tree.expand", { folder: node.name })}
                onClick={(e) => {
                  e.stopPropagation();
                  setOpen(node.id, !open);
                }}
              >
                <Icon name={open ? "down" : "right"} />
              </button>
            ) : (
              <span className="tw" />
            )}
            <span
              className={`cb${state === "checked" ? " on" : state === "mixed" ? " mixed" : ""}${node.converted ? "" : " off-dis"}`}
              aria-hidden="true"
              onClick={(e) => {
                e.stopPropagation();
                setFocusId(node.id);
                if (node.converted) onToggle(node);
              }}
            >
              {state === "checked" && <Icon name="check" />}
              {state === "mixed" && <Icon name="minus" />}
            </span>
            <span className="nm">
              {node.name}
              {!node.converted && (
                <span className="sub">
                  {unreadable ? (
                    <>
                      <Icon name="warn" /> {t("preview.tree.unreadable")}
                    </>
                  ) : (
                    `${t("preview.tree.notConverted")} · ${t(kindKey(node.container_class))}`
                  )}
                </span>
              )}
            </span>
            <span className="ct num">{unreadable ? t("common.none") : formatNumber(node.items, i18n.language)}</span>
          </div>
          {hasKids && open && <ul role="group">{renderList(node.children, depth + 1)}</ul>}
        </li>
      );
    });

  return (
    <ul className="tree" role="tree" aria-label={t("preview.tree.label")} aria-multiselectable="false" ref={root}>
      {renderList(folders, 0)}
    </ul>
  );
}

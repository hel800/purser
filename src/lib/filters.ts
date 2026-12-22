import type { Category, Todo } from "./db";
import { dueStatus, isThisWeek, isToday } from "./parse";

/** Category filter: a category id, `null` for all, `-1` for uncategorized. */
export type CategoryFilter = number | null;

export type DueFilter = "all" | "today" | "week" | "soon" | "overdue" | "nodate";

export const DUE_CYCLE: DueFilter[] = ["all", "today", "week", "soon", "overdue", "nodate"];

export const DUE_LABELS: Record<DueFilter, string> = {
  all: "Any due date",
  today: "Today",
  week: "This week",
  soon: "Soon or overdue",
  overdue: "Overdue",
  nodate: "No date",
};

export interface Group {
  id: number | null;
  category: string;
  color: string | null;
  todos: Todo[];
}

/** Category filter values present in the list, in list order, for the T cycle. */
export function categoryCycle(todos: Todo[]): CategoryFilter[] {
  const ids: CategoryFilter[] = [null];
  for (const t of todos) {
    const key = t.category_id ?? -1;
    if (!ids.includes(key)) ids.push(key);
  }
  return ids;
}

/**
 * The filter itself, or `null` (all) when it names a category no todo has any
 * more, e.g. after its last todo was completed elsewhere. Pass open todos only.
 */
export function existingCategory(todos: Todo[], filter: CategoryFilter): CategoryFilter {
  if (filter === null || filter === -1) return filter;
  return todos.some((t) => t.category_id === filter) ? filter : null;
}

/** Label and dot color for a category filter value. */
export function categoryInfo(
  todos: Todo[],
  filter: CategoryFilter
): { label: string; color: string | null } {
  if (filter === null) return { label: "All categories", color: null };
  if (filter === -1) return { label: "No category", color: null };
  const t = todos.find((t) => t.category_id === filter);
  return { label: t?.category_name ?? "?", color: t?.category_color ?? null };
}

export function nextCategory(todos: Todo[], current: CategoryFilter): CategoryFilter {
  const cycle = categoryCycle(todos);
  const i = cycle.indexOf(current);
  return cycle[(i + 1) % cycle.length] ?? null;
}

export function nextDue(current: DueFilter): DueFilter {
  const i = DUE_CYCLE.indexOf(current);
  return DUE_CYCLE[(i + 1) % DUE_CYCLE.length]!;
}

function matchesDue(t: Todo, filter: DueFilter): boolean {
  switch (filter) {
    case "all":
      return true;
    case "today":
      return t.due_at !== null && isToday(t.due_at);
    case "week":
      return t.due_at !== null && isThisWeek(t.due_at);
    case "soon":
      return dueStatus(t.due_at) !== null;
    case "overdue":
      return dueStatus(t.due_at) === "overdue";
    case "nodate":
      return t.due_at === null;
  }
}

export function filterTodos(todos: Todo[], category: CategoryFilter, due: DueFilter): Todo[] {
  return todos.filter(
    (t) => (category === null || (t.category_id ?? -1) === category) && matchesDue(t, due)
  );
}

/** Groups todos by category, keeping the SQL order (category, then due date). */
export function groupByCategory(todos: Todo[]): Group[] {
  const map = new Map<number, Group>();
  for (const t of todos) {
    const key = t.category_id ?? -1;
    if (!map.has(key)) {
      map.set(key, {
        id: t.category_id,
        category: t.category_name || "No category",
        color: t.category_color,
        todos: [],
      });
    }
    map.get(key)!.todos.push(t);
  }
  return [...map.values()];
}

/** View and filters handed between the popup and the full-size view, so
 *  toggling with L feels like resizing one window. */
export interface ViewState {
  view: "open" | "done";
  catFilter: CategoryFilter;
  dueFilter: DueFilter;
}

/**
 * Categories whose name contains `query` (case-insensitive), for the live
 * filter of the change-category menu. Names starting with the query come
 * first so the best completion sits on top; otherwise the order is kept.
 */
export function matchCategories(categories: Category[], query: string): Category[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return categories;
  const prefixMatches: Category[] = [];
  const innerMatches: Category[] = [];
  for (const category of categories) {
    const name = category.name.toLowerCase();
    if (name.startsWith(needle)) prefixMatches.push(category);
    else if (name.includes(needle)) innerMatches.push(category);
  }
  return [...prefixMatches, ...innerMatches];
}

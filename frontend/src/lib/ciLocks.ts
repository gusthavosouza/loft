// CI locks (#832): their row on Project settings › Delivery, right after the CI mode. Pure, so the words the tests
// check are the ones the page shows.
// No runtime imports of other lib files: `node --test` loads this file on its own.

/** One of the project's CI locks, with the other projects that list it too (none: no other does). */
export type SharedLock = { name: string; projects: string[] };

/** The row's line under its name. */
export const CI_LOCKS_LINE = "Things two CI runs can't use at once, like a port or a database. Projects that list the same name never run together.";

/** What the row's (?) explains. */
export const CI_LOCKS_HELP =
  "A project's CI runs never run together anyway. With more than one CI slot, runs of different projects do, unless both projects list the same CI lock. A run holds the CI locks its project listed when it started until it ends; a change counts at once for the runs that wait. CI locks aren't in the CI recipe: changing them needs no approval and keeps the green CI runs. A name has 1 to 64 characters: letters, numbers and . _ - : / @ +.";

/** The field's placeholder. */
export const CI_LOCKS_PLACEHOLDER = "port:5432";

/** "atlas", "atlas and forge", "atlas, forge and mill". */
function listOf(items: string[]): string {
  return items.length < 2 ? (items[0] ?? "") : `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;
}

/** What each CI lock of `project` shares, in the list's order: which other projects list it too, and that their CI
 *  runs never run together (`shared`), or that no other project lists it. The names are in backticks, for mono. */
export function sharedLines(project: string, locks: SharedLock[]): { text: string; shared: boolean }[] {
  return locks.map(({ name, projects }) => {
    if (!projects.length) return { text: `No other project lists \`${name}\`.`, shared: false };
    const one = projects.length === 1;
    return { text: `${listOf(projects)} ${one ? "lists" : "list"} \`${name}\` too: ${one ? "its" : "their"} CI runs and ${project}'s never run together.`, shared: true };
  });
}

/** The list once `typed` is added at its end: null when there's nothing to add (an empty field). The server checks
 *  the name and says why it refuses one. */
export function withLock(list: string[], typed: string): string[] | null {
  const name = typed.trim();
  return name ? [...list, name] : null;
}

/** The list without `name`. */
export const withoutLock = (list: string[], name: string) => list.filter((l) => l !== name);

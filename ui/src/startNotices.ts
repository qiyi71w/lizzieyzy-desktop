// Start-up notices come before the first-use guide: when both are due, the guide opens only once
// every notice is closed (dataMove.ts gives its notice; main.ts opens the guide).

let notices: Promise<unknown> = Promise.resolve();

/** A notice shown at start-up; `closed` settles when the user closes it. */
export function startNotice(closed: Promise<unknown>): void {
  notices = Promise.all([notices, closed]);
}

/** Settles once every start-up notice given so far is closed; at once when there is none. */
export function startNoticesClosed(): Promise<unknown> {
  return notices;
}
